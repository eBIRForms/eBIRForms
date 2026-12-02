//! The redesigned on-screen form page's host functions.
//!
//! The page (JavaScript) renders a form from `forms/forms-schema.json`
//! and binds every control by its rules-corpus key `k` (e.g.
//! `frm1601c:txtMonth`). Everything it needs about a draft goes through
//! bir-core's agent seam (`bir_core::forms::agent`): `fill` writes one box,
//! `compute`/`validate` run the form's own formulas and checks, `field_map`
//! reads every box back as official key -> string, and `save_draft` saves
//! the typed draft the way the painted page's "Save draft" does.
//!
//! Drafts open the way each painted page opens them (stored draft for the
//! taxpayer and period, else a new one built from the profile), reproduced
//! here because bir-shell cannot depend on bir-shell. A Form library
//! opening (`screen_form_sample`) always builds the new one and shows its
//! period and date boxes blank; the page never saves it.
//!
//! A box the profile filled is locked until the filer chooses Edit on it;
//! the edit then stays on this return's draft and never reaches the profile.
//! A box the profile left blank is an ordinary box.
//!
//! `screen_form_open` and `screen_form_validate` are asynchronous: the main
//! thread reads the database and parses arguments, and the returned future
//! runs compute, validation and the field map off the main thread without
//! touching the database (it is thread-local and not `Send`).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, OnceLock, PoisonError};

use bir_core::db::Database;
#[cfg(test)]
use bir_core::forms::agent::BoundBox;
// A page edit writes a draft path the way the penalty layer's trial does:
// one setter, bir-core's.
use bir_core::forms::agent::set_draft_path;
use bir_core::forms::agent::{self, AgentFormDef, AgentFormKind, Binding, BoxDef};
use bir_core::forms::queueable::{QueueableForm, QueueableKind};
use bir_core::forms::registry::FilingFrequency;
use bir_core::forms::{FilingPeriod, FilingStatus};
use bir_core::profile::TaxpayerProfile;
use gpui_shell::{HostArguments, HostError, HostModule, HostResult, HostValue};
use serde_json::{Map, Value, json};

use crate::bir_module::{json, to_json, with_database};

mod carry_forward;
mod catalogs;
mod combs;
mod conditions;
pub(crate) mod fact_asks;
mod penalties;
mod profile_prerequisites;
mod rows_1604;
mod rows_1700;
mod rows_2550m;
mod rows_2550q;
mod rows_annual_corporate;
mod rows_annual_individual;
mod rows_as_needed;
mod rows_donor_estate;
mod rows_dst_pt_vat;
mod rows_excise;
mod rows_income_q;
mod rows_monthly;
mod rows_withholding;

/// TypeScript appended to the `bir` module's declarations.
pub const DECLARATIONS: &str = r#"
export interface ScreenFormIndexEntry {
    c: string;
    t: string;
    rev: string;
    freq: string;
    pages: number;
    n: number;
    q: number;
}
export interface ScreenFormError {
    field: string;
    message: string;
    keys: string[];
    /** A notice the filer may mark checked without changing anything: the token `screen_form_check_notice` takes, and its button's label. */
    dismiss?: string;
    dismiss_label?: string;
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
    confirmed_at: string | null;
    /** What the page says about the stored return's send (refused, held, waiting, needs attention, sent ...); null for a sample, a new return, and where the status says it all. */
    send: SendState | null;
    /** A new amended return (`screen_form_amend`): the status of the filed return it amends. */
    amends?: ScreenFormStatus;
    /** Boxes another answer turns off right now, each with its tag ("Needs item 13 = Yes"; the page fades them). */
    off: Record<string, string>;
    /** Each party's Surcharge, Interest and Compromise boxes: locked at the computed amounts until Edit penalties opens them (sent as `unlocked`). */
    penalties: ScreenFormPenalties[];
    /** Each pooled address (by its first line) as the draft holds it: the page shows this, never the field map's cut lines. */
    pools: Record<string, string>;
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
    /** The profile field ids (`profile_save`'s `field`) whose "Save to profile?" answer is already remembered for this return's taxpayer and tax year (Q1·a): the page does not ask them again. */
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
    /** What the page may offer: `load` (a draft), `view` (read-only), `amend` (reached BIR, and the form has an amended-return answer), `keep`. */
    actions: ("load" | "view" | "amend" | "keep")[];
    submitted_at: string | null;
    /** The send `submitted_at` names was only simulated (a dry run): nothing reached BIR. */
    submitted_dry_run: boolean;
    confirmed_at: string | null;
}
export interface ScreenFormSamplePeriod {
    complete: boolean;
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
    /** A Draft's tax facts that are not set and change what it files (see `ScreenFormOpened.fact_errors`). */
    fact_errors?: ScreenFormError[];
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
    /** A saved sample: open the return it became with these (`screen_form_open`'s year, period and key). */
    opens?: { year: number; period: number; key: number | null };
    id?: number;
    status?: ScreenFormStatus;
    stored_period?: number | null;
    draft?: object;
}
export function screen_form_schema(form_code: string): object;
export function screen_forms_index(): ScreenFormIndexEntry[];
/** `key`: the exact stored return (a transaction's MMDD, 2553's quarter; gone, the open fails), else the latest of the period. `new_key`: no stored return, a new one started under that key (the typed date); `new_key_from`: the sample the host offered `new_key` for (its `created_at`). */
export function screen_form_open(tin: string, form_code: string, year: number, period: number, key?: number | null, new_key?: number | null, new_key_from?: string | null): Promise<ScreenFormOpened>;
/** The Form library's blank sample of a form for this taxpayer: reads no stored return and computes no penalty (its draft is marked). Saved once its period is set, it becomes that period's return; queue and print take the saved return. */
export function screen_form_sample(tin: string, form_code: string): Promise<ScreenFormOpened>;
/** A sample's typed period parts (key -> value): incomplete, an existing stored return, or a fresh sample for that period. */
/** A NEW amended return copied from a stored one that reached BIR; nothing is stored until it is saved. The filed version is kept in this return's history. */
export function screen_form_amend(tin: string, form_code: string, year: number, period: number, key?: number | null): Promise<ScreenFormOpened>;
/** An amended return's filed version from its history, read-only. */
export function screen_form_filed_original(form_code: string, snapshot_id: number): Promise<ScreenFormOpened>;
export function screen_form_sample_period(tin: string, form_code: string, parts: Record<string, string>): Promise<ScreenFormSamplePeriod>;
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
export function screen_form_print(form_code: string, draft: object): { path: string };
/** Print preview of a Form library sample as the page holds it, staged edits included and its held boxes blank. Nothing is saved and no period is needed; the preview then follows `screen_form_preview_sync`. */
export function screen_form_print_sample(form_code: string, draft: object, edits: Record<string, string | number | boolean | null>, unlocked?: string[]): { path: string };
/** Live sync: re-fill the open print preview for this form from the draft plus staged edits (in memory). No-op when no preview is open. */
export function screen_form_preview_sync(form_code: string, draft: object, edits: Record<string, string | number | boolean | null>, unlocked?: string[]): boolean;
/** What Queue does with the tax facts this return reads that are not set: `blocks` stop it (validation messages on the row of the fact's card), `warns` are said once in the Queue confirmation. Queue itself refuses while anything blocks. */
export function screen_form_queue_check(form_code: string, draft: object): { blocks: ScreenFormError[]; warns: string[] };
/** "Save to profile too": the boxes `keys` (`ScreenFormOpened.profile_save`) of a saved Draft go to the tax profile through the function owning each field; the profile boxes equal the profile again and the return is saved. A fact box's answer goes as the profile takes it; one with no profile meaning is refused ("That answer cannot be saved to the tax profile.") and nothing is written. `saved`: the fields' labels; `notes`: a branch that followed the head office now has its own value. */
export function screen_form_save_to_profile(form_code: string, year: number, period: number, draft: object, keys: string[]): { draft: object; values: Record<string, string>; pools: Record<string, string>; saved: string[]; notes: string[] };
/** Remember the "Save to profile?" answer for a taxpayer, tax year and profile field (`ProfileField::id()`, e.g. "line_of_business", "birth_date", "rdo_code"): `profile_ask:<tin>:<year>:<field>` in the host settings, so the page asks each field once (Q1·a). `answer` is "save" or "only"; the return itself is not changed and a later tax year asks again. */
export function screen_form_profile_asked(tin: string, year: number, field: string, answer: "save" | "only"): null;
/** Queue a saved draft; 1601C and 2551Q use queue_form_draft instead. */
export function screen_form_queue(form_code: string, draft: object): number;
/** Take a queued draft out of the queue; 1601C and 2551Q use cancel_queued. */
export function screen_form_cancel_queue(form_code: string, draft: object): null;
/** Record one-time notes (`ScreenFormOpened.notes` keys) as seen, each only if not yet recorded; the keys this call recorded, which are the notes to show. */
export function screen_form_notes_seen(keys: string[]): string[];
/** Mark a notice (`ScreenFormError.dismiss`) of a saved draft checked; the return is not changed. */
export function screen_form_check_notice(form_code: string, draft: object, token: string): null;
/** Forget exactly one preview's inline-clearance report after the filer cancels its removal question. */
export function screen_form_forget_inline_clearances(draft: object, generation: number, gates: string[]): null;
"#;

pub fn register(module: HostModule) -> HostModule {
    module
        .function("screen_form_schema", screen_form_schema)
        .function("screen_forms_index", |_| screen_forms_index())
        .async_function("screen_form_open", screen_form_open)
        .async_function("screen_form_sample", screen_form_sample)
        .async_function("screen_form_sample_period", screen_form_sample_period)
        .async_function("screen_form_amend", screen_form_amend)
        .async_function("screen_form_filed_original", screen_form_filed_original)
        .function("screen_form_fill", screen_form_fill)
        .function("screen_form_remove_row", screen_form_remove_row)
        .function("screen_form_use_profile", screen_form_use_profile)
        .async_function("screen_form_validate", screen_form_validate)
        .function("screen_form_save", screen_form_save)
        .function("screen_form_print", screen_form_print)
        .function("screen_form_print_sample", screen_form_print_sample)
        .function("screen_form_preview_sync", screen_form_preview_sync)
        .function("screen_form_queue_check", screen_form_queue_check)
        .function("screen_form_save_to_profile", screen_form_save_to_profile)
        .function("screen_form_profile_asked", screen_form_profile_asked)
        .function("screen_form_queue", screen_form_queue)
        .function("screen_form_cancel_queue", screen_form_cancel_queue)
        .function("screen_form_notes_seen", screen_form_notes_seen)
        .function("screen_form_check_notice", screen_form_check_notice)
        .function(
            "screen_form_forget_inline_clearances",
            screen_form_forget_inline_clearances,
        )
}

/// Record the one-time notes an opening offered as seen (D3), each by an
/// atomic insert-if-absent, and answer the keys this call recorded: the
/// notes the page keeps. Called by the page once it has drawn the opening,
/// so an opening that fails before then offers the note again. Of two
/// openings that both drew it, the one whose call records nothing takes it
/// off (it shows briefly there). Only one-time note keys are written.
fn screen_form_notes_seen(arguments: &HostArguments) -> HostResult {
    let keys: Vec<String> = match to_json(arguments.value(0)?) {
        Value::Array(keys) => keys
            .iter()
            .filter_map(|key| key.as_str().map(str::to_string))
            .collect(),
        _ => return Err(host_error("keys must be a list")),
    };
    if let Some(key) = keys
        .iter()
        .find(|key| !key.starts_with(rows_income_q::NOTE_SEEN_PREFIX))
    {
        return Err(host_error(format!("`{key}` is not a one-time note")));
    }
    let recorded = with_database(|db| {
        let mut recorded = Vec::new();
        for key in keys {
            if db
                .insert_setting_if_absent(&key, "1")
                .map_err(|error| host_error(error.to_string()))?
            {
                recorded.push(key.clone());
            }
            if let Some((pending, event)) =
                bir_core::forms::agent::draft_locks::pending_notices::pending_event_for_seen(&key)
            {
                let current_event = match db.get_setting(&pending) {
                    Ok(Some(stored)) => serde_json::from_str::<Value>(&stored)
                        .ok()
                        .and_then(|stored| stored["event"].as_str().map(str::to_string)),
                    Ok(None) => None,
                    Err(error) => {
                        tracing::warn!("reading pending gate notice {pending} failed: {error}");
                        None
                    }
                };
                // A seen key names one clearing event. If an import has already
                // replaced the pending row with a newer event, the old seen key
                // must not delete that newer notice.
                if current_event.as_deref() == Some(event.as_str())
                    && let Err(error) = db.delete_setting(&pending)
                {
                    tracing::warn!("removing pending gate notice {pending} failed: {error}");
                }
            }
        }
        Ok(recorded)
    })?;
    Ok(json(json!(recorded)))
}

/// Mark a saved draft's notice checked (D5: a 1604E row), as app state;
/// the return is not changed.
fn screen_form_check_notice(arguments: &HostArguments) -> HostResult {
    let kind = kind_of(arguments.string(0)?)?;
    let draft = draft_argument(arguments, 1)?;
    let token = arguments.string(2)?.to_owned();
    with_database(|db| rows_1604::check_notice(db, kind, &draft, &token).map_err(host_error))?;
    Ok(HostValue::Null)
}

fn screen_form_forget_inline_clearances(arguments: &HostArguments) -> HostResult {
    let draft = draft_argument(arguments, 0)?;
    let generation = arguments.integer(1)? as u64;
    let gates: BTreeSet<String> = serde_json::from_value(to_json(arguments.value(2)?))
        .map_err(|error| host_error(format!("gates must be strings: {error}")))?;
    forget_inline_clearances(clearance_report_id(&draft), generation, &gates);
    Ok(HostValue::Null)
}

fn host_error(message: impl Into<String>) -> HostError {
    HostError::new(message)
}

// ---------------------------------------------------------------- schema

/// One form of the on-screen schema. The schema files are parsed once, on
/// the first call; a form is built (its corrections applied) the first time
/// it is asked for, so opening one form does not pay for the other 42.
struct FormSchema {
    /// The form's code as lookups compare it ([`normalize_code`]).
    code: Option<String>,
    /// What the Form library lists of the form. No correction touches these
    /// entries, so the list is served without building a form.
    index: Value,
    /// The extracted entry and the form's reviewed corrections, until the
    /// build takes them.
    source: Mutex<Option<(Value, Option<Value>)>>,
    built: OnceLock<Value>,
    keys: OnceLock<BTreeSet<String>>,
}

impl FormSchema {
    /// The form's schema with its corrections applied, built on first use.
    fn built(&self) -> &Value {
        self.built.get_or_init(|| {
            let (mut form, fixes) = self
                .source
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
                .expect("a form's schema is built once");
            build_form(&mut form, fixes.as_ref());
            form
        })
    }

    /// Every control key `k` the built form shows (fields and table cells).
    fn keys(&self) -> &BTreeSet<String> {
        self.keys.get_or_init(|| {
            let mut keys = BTreeSet::new();
            let items = self.built()["parts"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|part| part["items"].as_array().into_iter().flatten());
            for item in items {
                for field in item["f"].as_array().into_iter().flatten() {
                    if let Some(key) = field["k"].as_str() {
                        keys.insert(key.to_string());
                    }
                }
                for row in item["keys"].as_array().into_iter().flatten() {
                    for key in row.as_array().into_iter().flatten() {
                        if let Some(key) = key.as_str() {
                            keys.insert(key.to_string());
                        }
                    }
                }
            }
            keys
        })
    }
}

/// The on-screen form schema as its files hold it: one entry per form of
/// `forms/forms-schema.json`, each with its reviewed corrections from
/// `forms/schema-overrides.json`, none built yet.
/// 1700's entry is replaced by `forms/screen-1700-v2018.json`: the
/// extracted entry follows the 2013 rule package, while the model, its
/// upload and the printed sheet are the January 2018 revision.
fn parse_form_schemas() -> Vec<FormSchema> {
    let mut forms: Vec<Value> =
        serde_json::from_str(include_str!("../../../forms/forms-schema.json"))
            .expect("forms/forms-schema.json is a JSON array of forms");
    let form_1700: Value =
        serde_json::from_str(include_str!("../../../forms/screen-1700-v2018.json"))
            .expect("forms/screen-1700-v2018.json is one form");
    for form in forms.iter_mut().filter(|form| form["c"] == "1700") {
        *form = form_1700.clone();
    }
    let mut overrides: Value =
        serde_json::from_str(include_str!("../../../forms/schema-overrides.json"))
            .expect("forms/schema-overrides.json is a JSON object");
    forms
        .into_iter()
        .map(|form| {
            let fixes = form["c"]
                .as_str()
                .and_then(|code| overrides.as_object_mut()?.remove(code));
            FormSchema {
                code: form["c"].as_str().map(normalize_code),
                index: json!({
                    "c": form["c"],
                    "t": form["t"],
                    "rev": form["rev"],
                    "freq": form["freq"],
                    "pages": form["pages"],
                    "n": form["n"],
                    "q": form["q"],
                }),
                source: Mutex::new(Some((form, fixes))),
                built: OnceLock::new(),
                keys: OnceLock::new(),
            }
        })
        .collect()
}

fn form_schemas() -> &'static [FormSchema] {
    static FORMS: OnceLock<Vec<FormSchema>> = OnceLock::new();
    FORMS.get_or_init(parse_form_schemas)
}

/// Every form's built schema, in the file's order. It builds them all:
/// only what must read every form (tests, the audit) asks for it.
#[cfg(test)]
fn schema() -> impl Iterator<Item = &'static Value> {
    form_schemas().iter().map(FormSchema::built)
}

/// One form's schema from its extracted entry and its reviewed corrections.
fn build_form(form: &mut Value, fixes: Option<&Value>) {
    let code = form["c"].as_str().unwrap_or_default().to_string();
    let code = code.as_str();
    if let Some(fixes) = fixes.and_then(Value::as_object) {
        apply_overrides(form, fixes);
        if let Some(layout) = fixes.get("layout") {
            apply_layout(form, layout);
        }
    }
    hide_repeated_occurrences(form);
    retype_by_binding(form, code);
    if code == "2551Q" {
        inject_2551q_not_applicable(form);
    }
    mark_radio_groups(form, code);
    rows_dst_pt_vat::mark_calendar_tables(form, code);
    rows_annual_corporate::mark_whole_pesos(form, code);
    rows_as_needed::mark_calendar_tables(form, code);
    rows_donor_estate::mark_schema(form, code);
    // PR 3: period pairs and from-to ranges join their boxes on one item
    // first, so mark_one_date sees 1600WP's two triples together.
    rows_as_needed::mark_periods(form, code);
    rows_as_needed::mark_one_date(form, code);
    combs::apply_combs(form, code);
    // 1701A's item 9, printed from `derived:` lines (PR 7).
    rows_annual_individual::mark_pools(form, code);
    // 1701 Part VIII item 6's hint from Part VII item 8 (P4-10).
    rows_annual_individual::mark_from(form, code);
    extend_dynamic_schedule_rows(form, code);
}

/// 2200A's official runtime appends Others rows without a source cap. This
/// version accepts twelve rows. The extracted schema knows only the three
/// printed rows; row 13 stays visible only so a write there is refused with
/// the cap sentence instead of silently doing nothing.
fn extend_dynamic_schedule_rows(form: &mut Value, code: &str) {
    if code != "2200A" {
        return;
    }
    for item in form["parts"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array_mut().into_iter().flatten())
    {
        if item["keys"][0][0] != "frm2200Av2020:txtSched1_xa_others1_Atc" {
            continue;
        }
        let first: Vec<String> = item["keys"][0]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        let keys = item["keys"].as_array_mut().unwrap();
        for row in 4..=13 {
            keys.push(Value::Array(
                first
                    .iter()
                    .map(|key| Value::from(key.replace("others1_", &format!("others{row}_"))))
                    .collect(),
            ));
        }
        item["rows"] = Value::from(13);
    }
}

/// What a number box holds, from the draft field it writes and its label:
/// a count or quantity (`number_of_*`, "No. of …", 2200M and 2200S's
/// volumes) or a tax rate (`tax_rate`,
/// `…_rate_percent`), else an amount. Other rates (2200M and 2200P's
/// specific excise rates, pesos per unit; 1602Q's BSP exchange rate) are
/// pesos and stay amounts.
#[derive(PartialEq)]
enum Quantity {
    Count,
    TaxRate,
    Amount,
}

fn quantity(path: &str, label: &str) -> Quantity {
    let leaf = path
        .rsplit('/')
        .find(|segment| !segment.is_empty() && !segment.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or_default();
    let words: Vec<&str> = leaf.split('_').collect();
    let label = label.to_ascii_lowercase();
    if leaf.starts_with("number_of")
        || ["count", "volume", "quantity"]
            .iter()
            .any(|w| words.contains(w))
        || ["no. of", "no of ", "number of", "volume", "quantity"]
            .iter()
            .any(|w| label.contains(w))
    {
        Quantity::Count
    } else if words.contains(&"rate") && (words.contains(&"tax") || words.contains(&"percent")) {
        Quantity::TaxRate
    } else {
        Quantity::Amount
    }
}

/// A plain text box that is one entry of a draft list another entry of
/// which keeps a whole date (1702MX's effectivity dates, columns A and C).
fn dated_list_entry(def: &AgentFormDef, key: &str) -> bool {
    use bir_core::forms::agent::DateFormat;
    // `/a/b/2` -> `/a/b`: only an entry of a list (a numeric last segment).
    let list = |path: &str| {
        path.rsplit_once('/')
            .filter(|(_, index)| !index.is_empty() && index.chars().all(|c| c.is_ascii_digit()))
            .map(|(list, _)| list.to_string())
    };
    let Some(Binding::Text { path, .. }) = def.bindings.get(key).map(|b| &b.binding) else {
        return false;
    };
    let Some(mine) = list(path) else {
        return false;
    };
    def.bindings.values().any(|bound| {
        matches!(&bound.binding, Binding::Text {
            path,
            date: Some(DateFormat::Mdy | DateFormat::Iso),
            part: None,
            ..
        } if list(path).as_deref() == Some(mine.as_str()))
    })
}

/// How a box is typed on the page: money only where its binding is an
/// amount (rule 7), a date where it holds a whole date (rule 4).
///
/// - A text binding is never money (2550Q's contact number, 1701MS's
///   taxpayer name take what the filer types, never "₱ 281,234,567.00").
/// - An amount binding is a peso box (1606's 17B Interest), a whole-number
///   one keeps the schema's type and, as money, shows whole pesos (`w`):
///   its draft field holds no centavos. Either one holding a count is a
///   number box, and a tax rate a percent box ([`quantity`]).
/// - A text binding that keeps a whole date is a date box, and so is a
///   plain text or unbound box the print sheet prints as a whole date
///   (2200T's payment dates, 2550Q's Return Period From) or a list entry
///   whose sibling keeps one: the page shows it as "Dec 10, 2020" and sends
///   MM/DD/YYYY. A box showing one part of a date stays that part's box.
/// - Unbound and computed boxes otherwise keep the schema's type.
fn page_type(
    def: &AgentFormDef,
    code: &str,
    key: &str,
    schema_type: &str,
    label: &str,
) -> (String, bool) {
    use bir_core::forms::agent::DateFormat;
    let binding = def.bindings.get(key).map(|bound| &bound.binding);
    if matches!(schema_type, "text" | "money" | "int" | "date") {
        let whole_date = matches!(
            binding,
            Some(Binding::Text {
                date: Some(DateFormat::Mdy | DateFormat::Iso),
                part: None,
                ..
            })
        );
        let plain = matches!(
            binding,
            None | Some(Binding::Text {
                date: None,
                part: None,
                ..
            })
        );
        if whole_date
            || (plain && (combs::printed_as_date(code, key) || dated_list_entry(def, key)))
        {
            return ("date".into(), false);
        }
    }
    let kept = (schema_type.to_string(), false);
    match binding {
        Some(Binding::Text { .. }) if schema_type == "money" => ("text".into(), false),
        Some(Binding::Amount { path, .. } | Binding::Whole { path, .. })
            if matches!(schema_type, "text" | "int" | "date" | "money" | "pct") =>
        {
            let whole = matches!(binding, Some(Binding::Whole { .. }));
            match quantity(path, label) {
                // A count bound to a decimal amount (an excise volume in
                // metric tons, a number of shares) takes decimals on the
                // official page: typing it as `int` would drop the point of
                // a pasted "9,876,543.21" and store 987654321. Only a whole
                // binding is ever the digits-only box.
                Quantity::Count if !whole => ("num".into(), false),
                Quantity::Count => ("int".into(), false),
                Quantity::TaxRate => ("pct".into(), false),
                Quantity::Amount if whole && schema_type == "money" => ("money".into(), true),
                Quantity::Amount if !whole && schema_type != "pct" => ("money".into(), false),
                Quantity::Amount => kept,
            }
        }
        _ => kept,
    }
}

/// The official 2551Q page has two Item 13 radios. The desktop also offers
/// "Not applicable" (`Item13Election::NotApplicable`). Inject that third
/// radio into the on-screen schema so the page can record it. The upload
/// map is unchanged.
fn inject_2551q_not_applicable(form: &mut Value) {
    let Some(parts) = form["parts"].as_array_mut() else {
        return;
    };
    for part in parts {
        let Some(items) = part["items"].as_array_mut() else {
            continue;
        };
        for item in items {
            let Some(fields) = item["f"].as_array_mut() else {
                continue;
            };
            if !fields
                .iter()
                .any(|field| field["k"] == "frm2551Qv2018:taxRate1")
            {
                continue;
            }
            for field in fields.iter_mut() {
                match field["k"].as_str() {
                    Some("frm2551Qv2018:taxRate1") => {
                        field["l"] = Value::from("Graduated income tax rate");
                    }
                    Some("frm2551Qv2018:taxRate2") => {
                        field["l"] = Value::from("8% income tax rate");
                    }
                    _ => {}
                }
            }
            if !fields
                .iter()
                .any(|field| field["k"] == "frm2551Qv2018:taxRateNA")
            {
                fields.push(json!({
                    "l": "Not applicable",
                    "t": "radio",
                    "k": "frm2551Qv2018:taxRateNA",
                }));
            }
        }
    }
}

/// Each box of a one-answer group carries its group's member count (`rg`,
/// from [`one_answer_groups`]), so the page unticks the ticked box of a
/// group of three or more however the group's boxes are split over items or
/// drawn (2200S's manner of payment is items 15 and 16 as radios and item 17
/// as a tick box). A radio without `rg` is in no group: the page never
/// sends its untick.
fn mark_radio_groups(form: &mut Value, code: &str) {
    let Some(kind) = AgentFormKind::from_code(code) else {
        return;
    };
    let groups = one_answer_groups(kind);
    let fields = form["parts"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array_mut().into_iter().flatten())
        .flat_map(|item| item["f"].as_array_mut().into_iter().flatten());
    for field in fields {
        if let Some((group, members)) = field["k"].as_str().and_then(|key| groups.get(key)) {
            field["rg"] = Value::from(*members);
            // The group's own id too, so the page sends a pick's "false"
            // only to members of the same host group (review F1): an item
            // can draw boxes of other groups beside it (1701MS's item 11
            // draws the taxpayer's and the spouse's).
            field["grp"] = Value::String(group.clone());
        }
    }
}

/// Apply [`page_type`] to every field, and to every schedule column whose
/// bound cells all agree: the page draws a box as its draft field reads (a
/// count as a whole number, a rate as a percent, an amount as money, whole
/// pesos where the binding is whole), whatever type the schema guessed from
/// the official control.
fn retype_by_binding(form: &mut Value, code: &str) {
    let Some(kind) = AgentFormKind::from_code(code) else {
        return;
    };
    let def = kind.definition();
    let binding = |key: &str| def.bindings.get(key).map(|bound| &bound.binding);
    let items = form["parts"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array_mut().into_iter().flatten());
    for item in items {
        for field in item["f"].as_array_mut().into_iter().flatten() {
            let (Some(key), Some(t)) = (field["k"].as_str(), field["t"].as_str()) else {
                continue;
            };
            let label = field["l"].as_str().unwrap_or_default().to_string();
            let (t, whole) = page_type(def, code, key, t, &label);
            field["t"] = Value::from(t);
            if whole {
                field["w"] = Value::Bool(true);
            }
        }
        let rows: Vec<Vec<String>> = item["keys"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|row| {
                row.as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|key| key.as_str().map(str::to_string))
                    .collect()
            })
            .collect();
        for (c, col) in item["cols"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let Some(t) = col["t"].as_str().map(str::to_string) else {
                continue;
            };
            let label = col["l"].as_str().unwrap_or_default().to_string();
            let bound: Vec<&String> = rows
                .iter()
                .filter_map(|row| row.get(c))
                .filter(|key| binding(key).is_some())
                .collect();
            let mut typed: BTreeSet<(String, bool)> = bound
                .iter()
                .map(|key| page_type(def, code, key, &t, &label))
                .collect();
            // A date column some of whose rows the binding data leaves as
            // plain text is a date column: plain text keeps the MM/DD/YYYY
            // the page sends.
            let plain_text = |key: &&String| {
                matches!(
                    binding(key),
                    Some(Binding::Text {
                        date: None,
                        part: None,
                        ..
                    })
                )
            };
            if typed.contains(&("date".to_string(), false))
                && bound
                    .iter()
                    .all(|key| plain_text(key) || page_type(def, code, key, &t, &label).0 == "date")
            {
                typed = BTreeSet::from([("date".to_string(), false)]);
            }
            if let [(t, whole)] = typed.into_iter().collect::<Vec<_>>().as_slice() {
                col["t"] = Value::from(t.as_str());
                if *whole {
                    col["w"] = Value::Bool(true);
                }
            }
        }
        // A table column whose every cell is bound to text (2200S's
        // `txtsched1TaxBracket{N}`, /others/N/tax_bracket) is a text column.
        let rows: Vec<Vec<String>> = item["keys"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|row| {
                row.as_array()
                    .into_iter()
                    .flatten()
                    .map(|key| key.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .collect();
        for (c, col) in item["cols"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let cells: Vec<&String> = rows.iter().filter_map(|row| row.get(c)).collect();
            let text = !cells.is_empty()
                && cells.iter().all(|key| {
                    matches!(
                        def.bindings.get(key.as_str()).map(|bound| &bound.binding),
                        Some(Binding::Text { .. })
                    )
                });
            if text && col["t"] == "money" {
                col["t"] = Value::from("text");
            }
        }
    }
}

/// A box the official form repeats (`X#occurrence-2`, `-3`, …: 2551Q's
/// email, 2200A's TIN, branch and name) is shown once: every later
/// occurrence is hidden. The serializer writes the same value to all of
/// them, so nothing is lost on save or print.
fn hide_repeated_occurrences(form: &mut Value) {
    let Some(parts) = form["parts"].as_array_mut() else {
        return;
    };
    for part in parts.iter_mut() {
        let Some(items) = part["items"].as_array_mut() else {
            continue;
        };
        for item in items.iter_mut() {
            let Some(fields) = item["f"].as_array_mut() else {
                continue;
            };
            for field in fields.iter_mut() {
                let later = field["k"]
                    .as_str()
                    .and_then(|k| k.rsplit_once("#occurrence-"))
                    .and_then(|(_, n)| n.parse::<u32>().ok())
                    .is_some_and(|n| n >= 2);
                if later {
                    field["t"] = Value::from("hidden");
                }
            }
        }
    }
}

/// Apply one form's corrections. Keys are a field key `k` (label, kind,
/// options or computed flag of that field, or of a schedule column when `k`
/// is a table cell)
/// or `item:<part>:<index>` (that item's printed label). `kind: "hidden"`
/// keeps the field for validation placement but the page does not draw it;
/// `why` is what a printed box the filer cannot fill says while blank.
/// The `evidence` text is provenance only.
fn apply_overrides(form: &mut Value, fixes: &serde_json::Map<String, Value>) {
    let set = |target: &mut Value, fix: &Value, kind_key: &str| {
        if let Some(label) = fix.get("label") {
            target["l"] = label.clone();
        }
        if let Some(kind) = fix.get("kind") {
            target[kind_key] = kind.clone();
        }
        if let Some(options) = fix.get("options") {
            target["o"] = options.clone();
        }
        // `why`: what a box the filer cannot fill says while it is blank
        // (a printed box the official program fills elsewhere or this app
        // files blank), so it never looks shut for no reason.
        if let Some(why) = fix.get("why") {
            target["why"] = why.clone();
        }
        // `computed: false` corrects a field the extractor marked computed
        // although the filer chooses it (1606 Item 31).
        if let Some(computed) = fix.get("computed").and_then(Value::as_bool)
            && let Some(object) = target.as_object_mut()
        {
            if computed {
                object.insert("c".into(), Value::from(1));
            } else {
                object.remove("c");
            }
        }
    };
    let Some(parts) = form["parts"].as_array_mut() else {
        return;
    };
    // Tables first, so a cell key's correction (a column's options) finds
    // the table it belongs to.
    for (key, fix) in fixes {
        if let Some(part) = key.strip_prefix("table:") {
            append_table(parts, part, fix);
        }
    }
    // `move:<field key>` with `to: "<part>:<item>"`: a field the extractor
    // grouped under the wrong item moves to the printed item it belongs to.
    // `to: "<part>:new:<no>"` with `item: {l, order}` moves it to printed
    // item `<no>` (one per `<no>` and heading), which the extractor left
    // out, appended at the part's end.
    // The emptied item stays (indexes hold) and the page skips it.
    for (key, fix) in fixes {
        if let Some(field_key) = key.strip_prefix("move:") {
            move_field(parts, field_key, fix);
        }
    }
    // Added items sit after every extracted item, ordered by their `order`
    // (the overrides map's own order is not relied on).
    for part in parts.iter_mut() {
        if let Some(items) = part["items"].as_array_mut() {
            let first = items
                .iter()
                .position(|it| it["added"] == true)
                .unwrap_or(items.len());
            items[first..].sort_by_key(|it| it["order"].as_i64().unwrap_or(i64::MAX));
        }
    }
    let mut places = KeyPlaces::of(parts);
    for (key, fix) in fixes {
        if key.starts_with("table:") || key.starts_with("move:") {
            continue;
        }
        // `add:<part>:<item>`: a bound control the extracted schema left out,
        // appended to that item (`fields`: `{k, l, t}`).
        if let Some(rest) = key.strip_prefix("add:") {
            let mut at = rest.split(':').filter_map(|n| n.parse::<usize>().ok());
            if let (Some(p), Some(i)) = (at.next(), at.next())
                && let Some(item) = parts.get_mut(p).and_then(|part| part["items"].get_mut(i))
                && let Some(fields) = fix["fields"].as_array()
            {
                let first = match item["f"].as_array_mut() {
                    Some(existing) => {
                        existing.extend(fields.iter().cloned());
                        existing.len() - fields.len()
                    }
                    None => {
                        item["f"] = Value::Array(fields.clone());
                        0
                    }
                };
                // A later correction may name a control added here.
                for (offset, field) in fields.iter().enumerate() {
                    if let Some(k) = field["k"].as_str() {
                        places.fields.entry(k.to_string()).or_default().push([
                            p,
                            i,
                            first + offset,
                        ]);
                    }
                }
            }
            continue;
        }
        if let Some(rest) = key.strip_prefix("item:") {
            let mut indexes = rest.split(':').filter_map(|n| n.parse::<usize>().ok());
            if let (Some(p), Some(i)) = (indexes.next(), indexes.next())
                && let Some(item) = parts.get_mut(p).and_then(|part| part["items"].get_mut(i))
                && let Some(label) = fix.get("label")
            {
                item["l"] = label.clone();
            }
            continue;
        }
        for &[p, i, f] in places.fields.get(key.as_str()).into_iter().flatten() {
            if let Some(field) = item_at(parts, p, i)
                .and_then(|item| item.get_mut("f"))
                .and_then(|fields| fields.get_mut(f))
            {
                set(field, fix, "t");
            }
        }
        for &[p, i, c] in places.columns.get(key.as_str()).into_iter().flatten() {
            if let Some(col) = item_at(parts, p, i)
                .and_then(|item| item.get_mut("cols"))
                .and_then(|cols| cols.get_mut(c))
            {
                set(col, fix, "t");
            }
        }
    }
}

/// Item `i` of part `p`.
fn item_at(parts: &mut [Value], p: usize, i: usize) -> Option<&mut Value> {
    parts.get_mut(p)?.get_mut("items")?.get_mut(i)
}

/// Where a form's control keys sit, read once for [`apply_overrides`]: a form
/// has thousands of corrections, and finding each one by walking every field
/// and table cell of the form was most of the cost of building the schema.
/// `[part, item, n]`: `fields` names the n-th field of an item, `columns`
/// the column of a schedule table that holds the key as a cell.
#[derive(Default)]
struct KeyPlaces {
    fields: BTreeMap<String, Vec<[usize; 3]>>,
    columns: BTreeMap<String, Vec<[usize; 3]>>,
}

impl KeyPlaces {
    fn of(parts: &[Value]) -> Self {
        let mut places = Self::default();
        for (p, part) in parts.iter().enumerate() {
            let items = part["items"].as_array().into_iter().flatten();
            for (i, item) in items.enumerate() {
                for (f, field) in item["f"].as_array().into_iter().flatten().enumerate() {
                    if let Some(k) = field["k"].as_str() {
                        places
                            .fields
                            .entry(k.to_string())
                            .or_default()
                            .push([p, i, f]);
                    }
                }
                // A key's column in a table is where its first row holds it.
                let mut seen = BTreeSet::new();
                for row in item["keys"].as_array().into_iter().flatten() {
                    let Some(row) = row.as_array() else {
                        continue;
                    };
                    let mut in_row = BTreeSet::new();
                    for (c, cell) in row.iter().enumerate() {
                        if let Some(k) = cell.as_str()
                            && !seen.contains(k)
                            && in_row.insert(k)
                        {
                            places
                                .columns
                                .entry(k.to_string())
                                .or_default()
                                .push([p, i, c]);
                        }
                    }
                    seen.extend(in_row);
                }
            }
        }
        places
    }
}

/// A `layout` correction: the printed sheet's own structure for a form whose
/// extracted items follow another numbering (the official program's
/// fields.json). `parts: [{n, items: [{no, l, k: [field keys]} |
/// {table: <cell key>}], keep}]` rebuilds the form in that order, after
/// every other correction; a `table` entry takes the whole schedule table
/// holding that cell, and `keep: <part index>` appends that extracted part's
/// items (less what the layout names elsewhere) unchanged, its name too when
/// `n` is absent. Whatever the layout does not name keeps its own label and
/// goes to a last part (`rest`, "Not on the printed sheet") without an item
/// number, so no control is lost. A `k` may name a cell of an extracted
/// table: that cell becomes a field of the item (the table is then taken
/// apart, so a layout naming one of its cells names them all). An item with
/// no control but a `note` is a printed item the official program gives no
/// box; the page shows its caption and the note.
fn apply_layout(form: &mut Value, layout: &Value) {
    let Some(old_parts) = form["parts"].as_array().cloned() else {
        return;
    };
    let specs: Vec<&Value> = layout["parts"].as_array().into_iter().flatten().collect();
    let named_items = || {
        specs
            .iter()
            .flat_map(|p| p["items"].as_array().into_iter().flatten())
    };
    // What the layout places itself: field keys, and every cell of a named table.
    let mut claimed: BTreeSet<String> = named_items()
        .flat_map(|it| {
            it["k"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(grid_keys(it))
        })
        .filter_map(|k| k.as_str().map(str::to_string))
        .collect();
    let table_keys = |item: &Value| -> Vec<String> {
        item["keys"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|row| row.as_array().into_iter().flatten())
            .filter_map(|k| k.as_str().map(str::to_string))
            .collect()
    };
    let mut fields: BTreeMap<String, (Value, Value)> = BTreeMap::new();
    let mut tables: Vec<Value> = Vec::new();
    for part in &old_parts {
        for item in part["items"].as_array().into_iter().flatten() {
            if item.get("rows").is_some() {
                tables.push(item.clone());
            }
            for field in item["f"].as_array().into_iter().flatten() {
                if let Some(key) = field["k"].as_str() {
                    fields.insert(key.to_string(), (field.clone(), item["p"].clone()));
                }
            }
        }
    }
    // A cell the layout names by key leaves its extracted table and takes
    // that column's caption and type as a field (2550Q's Items 42, 47 and
    // 56 "Others (Specify)" lines, which the extractor drew as one table).
    for table in &tables {
        for row in table["keys"].as_array().into_iter().flatten() {
            for (c, cell) in row.as_array().into_iter().flatten().enumerate() {
                let Some(key) = cell.as_str().filter(|key| claimed.contains(*key)) else {
                    continue;
                };
                let col = &table["cols"][c];
                let mut field = json!({"k": key, "l": col["l"].clone(), "t": col["t"].clone()});
                for flag in ["c", "w"] {
                    if col.get(flag).is_some() {
                        field[flag] = col[flag].clone();
                    }
                }
                fields
                    .entry(key.to_string())
                    .or_insert((field, table["p"].clone()));
            }
        }
    }
    // What a `grid` may name: the loose fields, and (PR 6, 1604C/E/F Part
    // II) the cells of an extracted table, each as a field of its column on
    // the table's page. A grid naming no table cell builds what it built.
    let mut grid_fields = fields.clone();
    for table in &tables {
        for row in table["keys"].as_array().into_iter().flatten() {
            for (c, key) in row.as_array().into_iter().flatten().enumerate() {
                let (Some(key), Some(col)) = (key.as_str(), table["cols"].get(c)) else {
                    continue;
                };
                let mut field = json!({ "k": key, "l": col["l"].clone(), "t": col["t"].clone() });
                for flag in ["c", "o", "w"] {
                    if let Some(value) = col.get(flag) {
                        field[flag] = value.clone();
                    }
                }
                grid_fields
                    .entry(key.to_string())
                    .or_insert((field, table["p"].clone()));
            }
        }
    }
    let wanted_tables: Vec<&str> = named_items()
        .filter_map(|it| it["table"].as_str())
        .collect();
    for table in &tables {
        let keys = table_keys(table);
        if keys.iter().any(|k| wanted_tables.contains(&k.as_str())) {
            claimed.extend(keys);
        }
    }
    // An extracted table goes whole: a layout that names only some of its
    // cells would drop the rest from the page, so it is a broken override.
    for table in &tables {
        let keys = table_keys(table);
        let taken = keys.iter().filter(|k| claimed.contains(*k)).count();
        if taken > 0 && taken < keys.len() {
            panic!(
                "{}: schema-overrides.json layout names {taken} of the {} cells of table {:?} (first cell {}); name every cell or none",
                form["c"].as_str().unwrap_or("?"),
                keys.len(),
                table["l"].as_str().unwrap_or(""),
                keys[0]
            );
        }
    }
    let mut kept = BTreeSet::new();
    // An extracted item less what the layout claims; None when nothing is left.
    let remainder = |item: &Value, claimed: &BTreeSet<String>, number: bool| -> Option<Value> {
        if item.get("rows").is_some() {
            let keys = table_keys(item);
            if keys.iter().any(|k| claimed.contains(k)) {
                return None;
            }
            // A table whose every column an override hides (0619F's Part
            // III, which the official program keeps disabled) is no table
            // on the page: its cells stay in the form as hidden boxes.
            let cols = item["cols"].as_array().cloned().unwrap_or_default();
            if !cols.is_empty() && cols.iter().all(|col| col["t"] == "hidden") {
                let mut hidden = item.clone();
                let object = hidden.as_object_mut()?;
                for gone in ["rows", "cols", "keys", "start"] {
                    object.remove(gone);
                }
                hidden["f"] = Value::Array(
                    keys.iter()
                        .map(|key| json!({ "k": key, "l": key, "t": "hidden" }))
                        .collect(),
                );
                if !number {
                    hidden["no"] = Value::from("");
                }
                return Some(hidden);
            }
            return Some(item.clone());
        }
        let left: Vec<Value> = item["f"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| f["k"].as_str().is_some_and(|k| !claimed.contains(k)))
            .cloned()
            .collect();
        if left.is_empty() {
            return None;
        }
        let mut item = item.clone();
        item["f"] = Value::Array(left);
        if !number {
            item["no"] = Value::from("");
        }
        Some(item)
    };
    let mut parts = Vec::new();
    for spec in &specs {
        let mut items = Vec::new();
        for entry in spec["items"].as_array().into_iter().flatten() {
            if let Some(cell) = entry["table"].as_str() {
                if let Some(table) = tables
                    .iter()
                    .find(|t| table_keys(t).iter().any(|k| k == cell))
                {
                    items.push(table.clone());
                }
                continue;
            }
            if entry.get("grid").is_some() {
                // A grid that cannot be built is a broken override, never a
                // silently missing table (its keys are claimed already).
                let table = grid_table(entry, &grid_fields).unwrap_or_else(|error| {
                    panic!(
                        "{}: schema-overrides.json layout grid {}: {}",
                        form["c"].as_str().unwrap_or("?"),
                        entry["l"],
                        bir_core::logging::redact_secrets(&error.to_string())
                    )
                });
                items.push(table);
                continue;
            }
            // A printed item with no box in the official program (1601EQ's
            // item 24): its number and caption, and the note saying so.
            if let Some(note) = entry["note"].as_str() {
                items.push(json!({ "no": entry["no"].clone(), "l": entry["l"].clone(), "p": entry["p"].clone(), "f": [], "note": note }));
                continue;
            }
            let mut page = Value::Null;
            let chosen: Vec<Value> = entry["k"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter_map(|key| fields.get(key).cloned())
                .map(|(field, p)| {
                    if page.is_null() {
                        page = p;
                    }
                    field
                })
                .collect();
            if !chosen.is_empty() {
                items.push(json!({ "no": entry["no"].clone(), "l": entry["l"].clone(), "p": page, "f": chosen }));
            } else if let Some(note) = entry["note"].as_str() {
                // A printed item the official program has no control for
                // (2550Q's Part III payment lines): its caption and why it
                // takes no entry here.
                items.push(json!({ "no": entry["no"].clone(), "l": entry["l"].clone(), "p": entry["p"].clone(), "f": [], "note": note }));
            }
        }
        let mut name = spec["n"].clone();
        if let Some(i) = spec["keep"].as_u64().map(|i| i as usize)
            && let Some(old) = old_parts.get(i)
        {
            kept.insert(i);
            if name.is_null() {
                name = old["n"].clone();
            }
            items.extend(
                old["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|it| remainder(it, &claimed, true)),
            );
        }
        parts.push(json!({ "n": name, "items": items }));
    }
    // The rest, in its extracted order and grouping.
    let rest: Vec<Value> = old_parts
        .iter()
        .enumerate()
        .filter(|(i, _)| !kept.contains(i))
        .flat_map(|(_, part)| part["items"].as_array().cloned().unwrap_or_default())
        .filter_map(|it| remainder(&it, &claimed, false))
        .collect();
    if !rest.is_empty() {
        let name = layout["rest"]
            .as_str()
            .unwrap_or("Not on the printed sheet");
        parts.push(json!({ "n": name, "items": rest }));
    }
    form["parts"] = Value::Array(parts);
}

/// The field keys of a layout `grid` entry, row by row.
fn grid_keys(entry: &Value) -> impl Iterator<Item = &Value> {
    entry["grid"]["keys"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|row| row.as_array().into_iter().flatten())
}

/// A layout `grid` entry: `{no, l, grid: {cols: [captions], keys: [[row
/// keys]], start, row_labels: {caption, rows}}}` becomes one schedule
/// table of those boxes, wherever the extractor put them. Each column
/// takes its first row's type and computed flag (the overrides already
/// applied); `row_labels` are the sheet's preprinted row captions (1603Q
/// Schedule I's recipients). An error when it has no rows, an empty or
/// ragged row, or a key that is not a field of the form.
fn grid_table(entry: &Value, fields: &BTreeMap<String, (Value, Value)>) -> Result<Value, String> {
    let grid = &entry["grid"];
    let keys: Vec<Vec<String>> = grid["keys"]
        .as_array()
        .ok_or("has no `keys` rows")?
        .iter()
        .map(|row| {
            row.as_array()
                .into_iter()
                .flatten()
                .filter_map(|k| k.as_str().map(str::to_string))
                .collect()
        })
        .collect();
    let first = keys.first().ok_or("has no rows")?;
    if first.is_empty() || keys.iter().any(|row| row.len() != first.len()) {
        return Err("has an empty row or rows of different lengths".to_string());
    }
    if let Some(key) = keys.iter().flatten().find(|key| !fields.contains_key(*key)) {
        return Err(format!("names `{key}`, which is not a field of the form"));
    }
    let captions = grid["cols"].as_array().cloned().unwrap_or_default();
    let cols: Vec<Value> = first
        .iter()
        .enumerate()
        .map(|(c, key)| {
            let (field, _) = &fields[key];
            let mut col = json!({
                "l": captions.get(c).cloned().unwrap_or_else(|| field["l"].clone()),
                "t": field["t"].clone(),
            });
            for flag in ["c", "o"] {
                if let Some(value) = field.get(flag) {
                    col[flag] = value.clone();
                }
            }
            col
        })
        .collect();
    let mut table = json!({
        "no": entry["no"].clone(),
        "l": entry["l"].clone(),
        "p": fields[&first[0]].1.clone(),
        "cols": cols,
        "rows": keys.len(),
        "keys": keys,
    });
    if let Some(start) = grid["start"].as_u64() {
        table["start"] = Value::from(start);
    }
    if grid.get("row_labels").is_some() {
        table["row_labels"] = grid["row_labels"].clone();
    }
    // `numbered: false`: the row captions stand in for the row numbers
    // (PR 6: the 1604 Part II sheets print no row numbers).
    if grid["numbered"] == false {
        table["numbered"] = Value::Bool(false);
    }
    Ok(table)
}

/// Take the field `key` out of its item and append it to the item `fix.to`
/// names (`<part>:<item>`, or `<part>:new:<no>` for a printed item the
/// extractor left out). Nothing changes when the field or target is missing.
fn move_field(parts: &mut [Value], key: &str, fix: &Value) {
    let to: Vec<&str> = fix["to"].as_str().unwrap_or_default().split(':').collect();
    let Some(p) = to.first().and_then(|n| n.parse::<usize>().ok()) else {
        return;
    };
    let new_no = match to.as_slice() {
        [_, "new", no] => Some(*no),
        _ => None,
    };
    let index = to.get(1).and_then(|n| n.parse::<usize>().ok());
    let Some(items) = parts.get(p).and_then(|part| part["items"].as_array()) else {
        return;
    };
    if new_no.is_none() && index.is_none_or(|i| i >= items.len()) {
        return;
    }
    let mut taken = None;
    for part in parts.iter_mut() {
        for item in part["items"].as_array_mut().into_iter().flatten() {
            let page = item["p"].clone();
            if let Some(fields) = item["f"].as_array_mut()
                && let Some(n) = fields.iter().position(|f| f["k"] == key)
            {
                taken = Some((fields.remove(n), page));
            }
        }
    }
    let Some((field, page)) = taken else {
        return;
    };
    let Some(items) = parts[p]["items"].as_array_mut() else {
        return;
    };
    let i = match new_no {
        Some(no) => match items
            .iter()
            .position(|it| it["added"] == true && it["no"] == no && it["l"] == fix["item"]["l"])
        {
            Some(i) => i,
            None => {
                items.push(json!({
                    "no": no,
                    "l": fix["item"]["l"].clone(),
                    "p": page,
                    "f": [],
                    "added": true,
                    "order": fix["item"]["order"].clone(),
                }));
                items.len() - 1
            }
        },
        None => index.unwrap_or_default(),
    };
    match items[i]["f"].as_array_mut() {
        Some(fields) => fields.push(field),
        None => items[i]["f"] = Value::Array(vec![field]),
    }
}

/// A `table:<part>:<name>` correction: the row-template fields `templates`
/// of part `<part>` (keys with `{index}`, in column order) become a schedule
/// table appended to that part, with rows `rows[0]..=rows[1]` (`{index}`
/// replaced by the row number, in the template key or in its `row_keys`
/// pattern when the official row key differs) and `cols` captions; the
/// template fields are hidden. Appending keeps every existing
/// `item:<part>:<index>` correction pointing at the same item. Each row key
/// must be a box the agent definition binds (a test checks).
fn append_table(parts: &mut [Value], spec: &str, fix: &Value) {
    let Some(at) = spec
        .split(':')
        .next()
        .and_then(|p| p.parse::<usize>().ok())
        .filter(|p| *p < parts.len())
    else {
        return;
    };
    let wanted: Vec<&str> = fix["templates"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let (first, last) = (
        fix["rows"][0].as_u64().unwrap_or(1),
        fix["rows"][1].as_u64().unwrap_or(0),
    );
    let captions = fix["cols"].as_array().cloned().unwrap_or_default();
    // Find every template first; hide them only when the table can be built.
    let mut found: BTreeMap<&str, Value> = BTreeMap::new();
    let mut page = Value::Null;
    for item in parts[at]["items"].as_array().into_iter().flatten() {
        for field in item["f"].as_array().into_iter().flatten() {
            let key = field["k"].as_str().unwrap_or_default();
            if let Some(name) = wanted.iter().find(|w| **w == key) {
                found.insert(name, field.clone());
                page = item["p"].clone();
            }
        }
        // A row template can also be a cell of an extracted table (2550Q's
        // Items 42, 47 and 56 popups sit in the Item 42 table's columns);
        // it takes that column's type, and an override hides the column.
        for row in item["keys"].as_array().into_iter().flatten() {
            for (c, cell) in row.as_array().into_iter().flatten().enumerate() {
                let key = cell.as_str().unwrap_or_default();
                if let Some(name) = wanted.iter().find(|w| **w == key) {
                    let col = &item["cols"][c];
                    let mut field = json!({"k": key, "l": col["l"].clone(), "t": col["t"].clone()});
                    if col.get("c").is_some() {
                        field["c"] = col["c"].clone();
                    }
                    found.insert(name, field);
                    page = item["p"].clone();
                }
            }
        }
    }
    let templates: Vec<Value> = wanted.iter().filter_map(|k| found.remove(k)).collect();
    if templates.is_empty() || templates.len() != wanted.len() {
        return;
    }
    let cols: Vec<Value> = templates
        .iter()
        .enumerate()
        .map(|(i, field)| {
            let mut col = json!({
                "l": captions.get(i).cloned().unwrap_or_else(|| field["l"].clone()),
                "t": field["t"].clone(),
            });
            if field.get("c").is_some() {
                col["c"] = field["c"].clone();
            }
            col
        })
        .collect();
    let keys: Vec<Value> = (first..=last)
        .map(|row| {
            Value::Array(
                templates
                    .iter()
                    .map(|field| {
                        let template = field["k"].as_str().unwrap_or_default();
                        let pattern = fix["row_keys"][template].as_str().unwrap_or(template);
                        Value::from(pattern.replace("{index}", &row.to_string()))
                    })
                    .collect(),
            )
        })
        .collect();
    // A concrete row field the extractor listed is a table cell now: drop
    // the loose copy, in whichever part it sits (one control, one place;
    // 2550Q splits its first two schedule rows across two parts). Row
    // templates stay, hidden.
    let cells: BTreeSet<&str> = keys
        .iter()
        .flat_map(|row| row.as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    for item in parts
        .iter_mut()
        .flat_map(|part| part["items"].as_array_mut().into_iter().flatten())
    {
        if let Some(fields) = item["f"].as_array_mut() {
            fields.retain(|field| !cells.contains(field["k"].as_str().unwrap_or_default()));
            for field in fields.iter_mut() {
                if wanted.contains(&field["k"].as_str().unwrap_or_default()) {
                    field["t"] = Value::from("hidden");
                }
            }
        }
    }
    if let Some(items) = parts[at]["items"].as_array_mut() {
        let mut table = json!({
            "no": fix["no"].clone(),
            "l": fix["label"].clone(),
            "p": page,
            "cols": cols,
            "rows": keys.len(),
            "keys": keys,
        });
        // `start`: the number the first row shows, when a continuation
        // table picks up after the printed rows (1707A's row 4 onward).
        if let Some(start) = fix["start"].as_u64() {
            table["start"] = Value::from(start);
        }
        items.push(table);
    }
}

/// `1601-C`, `form 1601c` -> `1601C`.
fn normalize_code(code: &str) -> String {
    let upper = code.trim().to_ascii_uppercase();
    let upper = upper.strip_prefix("FORM").unwrap_or(&upper);
    upper.chars().filter(char::is_ascii_alphanumeric).collect()
}

fn schema_entry(form_code: &str) -> Option<&'static Value> {
    let wanted = normalize_code(form_code);
    form_schemas()
        .iter()
        .find(|form| form.code.as_deref() == Some(&wanted))
        .map(FormSchema::built)
}

/// Whether the schema marks `key` computed (`c`), as a field or as its
/// table column.
fn schema_computed(form_code: &str, key: &str) -> bool {
    // The schema writes the flag as `1`.
    let flagged = |c: &Value| c.as_bool() == Some(true) || c.as_u64() == Some(1);
    let Some(form) = schema_entry(form_code) else {
        return false;
    };
    form["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array().into_iter().flatten())
        .any(|item| {
            let field = item["f"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|f| f["k"] == key && flagged(&f["c"]));
            let cell = item["keys"].as_array().into_iter().flatten().any(|row| {
                row.as_array()
                    .into_iter()
                    .flatten()
                    .position(|k| k == key)
                    .is_some_and(|c| flagged(&item["cols"][c]["c"]))
            });
            field || cell
        })
}

/// Each field the schema gives a `why` (an override's reviewed reason a
/// printed box cannot be filled here), with that reason.
fn schema_whys(form_code: &str) -> Vec<(String, String)> {
    let Some(form) = schema_entry(form_code) else {
        return Vec::new();
    };
    form["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array().into_iter().flatten())
        .flat_map(|item| item["f"].as_array().into_iter().flatten())
        .filter_map(|field| {
            Some((
                field["k"].as_str()?.to_string(),
                field["why"].as_str()?.to_string(),
            ))
        })
        .collect()
}

/// Every control key `k` the schema shows for a form (fields and table cells).
fn schema_keys(form_code: &str) -> &'static BTreeSet<String> {
    static EMPTY: BTreeSet<String> = BTreeSet::new();
    let wanted = normalize_code(form_code);
    form_schemas()
        .iter()
        .find(|form| form.code.as_deref() == Some(&wanted))
        .map_or(&EMPTY, FormSchema::keys)
}

fn screen_form_schema(arguments: &HostArguments) -> HostResult {
    let code = arguments.string(0)?;
    schema_entry(code)
        .cloned()
        .map(json)
        .ok_or_else(|| host_error(format!("no on-screen schema for form {code}")))
}

fn screen_forms_index() -> HostResult {
    Ok(HostValue::Array(
        form_schemas()
            .iter()
            .map(|form| json(form.index.clone()))
            .collect(),
    ))
}

// ----------------------------------------------------------- open drafts

fn kind_of(form_code: &str) -> Result<AgentFormKind, HostError> {
    AgentFormKind::from_code(form_code).ok_or_else(|| {
        host_error(format!(
            "unknown form `{form_code}`; use one of the 43 BIR form codes, e.g. 1601C"
        ))
    })
}

/// The period a form's page opens for: month 1-12, quarter 1-4, `0` for an
/// annual return, the open-ended key (at least 1) otherwise.
fn page_period(code: &str, period: i64) -> Result<u8, String> {
    let frequency = bir_core::forms::find_form(code)
        .map(|form| form.frequency.clone())
        .unwrap_or(FilingFrequency::Annual);
    let period =
        u8::try_from(period).map_err(|_| format!("{code}: period {period} is out of range"))?;
    match frequency {
        FilingFrequency::Monthly if (1..=12).contains(&period) => Ok(period),
        FilingFrequency::Monthly => Err(format!("{code} is monthly: period must be 1-12")),
        FilingFrequency::Quarterly if (1..=4).contains(&period) => Ok(period),
        FilingFrequency::Quarterly => Err(format!("{code} is quarterly: period must be 1-4")),
        FilingFrequency::Annual => Ok(0),
        FilingFrequency::OpenEnded => Ok(period.max(1)),
    }
}

fn read_error(code: &str, error: impl std::fmt::Display) -> String {
    format!("the stored {code} draft could not be read: {error}")
}

/// The stored generic-queue draft in `period`'s column; none without a
/// store (a Form library sample never reads the taxpayer's returns).
fn stored<F: QueueableForm>(
    db: Option<&Database>,
    tin: &str,
    year: u16,
    period: i64,
) -> Result<Option<F>, String> {
    let Some(db) = db else {
        return Ok(None);
    };
    db.get_queueable_draft::<F>(tin, year, period)
        .map_err(|error| read_error(F::FORM_CODE, error))
}

/// The most recently updated stored draft among `periods` that `keep` accepts.
fn latest<F: QueueableForm>(
    db: Option<&Database>,
    tin: &str,
    year: u16,
    periods: impl IntoIterator<Item = i64>,
    keep: impl Fn(&F) -> bool,
) -> Result<Option<F>, String> {
    let mut best: Option<F> = None;
    for period in periods {
        if let Some(draft) = stored::<F>(db, tin, year, period)?
            && keep(&draft)
            && best
                .as_ref()
                .is_none_or(|current| draft.lifecycle().updated_at > current.lifecycle().updated_at)
        {
            best = Some(draft);
        }
    }
    Ok(best)
}

/// An annual return stored before the generic queue (NULL period column,
/// period key `A`): the first save adopts the row.
fn stored_annual<F: QueueableForm>(
    db: Option<&Database>,
    tin: &str,
    year: u16,
) -> Result<Option<F>, String> {
    match (stored::<F>(db, tin, year, 0)?, db) {
        (Some(draft), _) => Ok(Some(draft)),
        (None, Some(db)) => db
            .get_form_draft_v2::<F>(tin, F::FORM_CODE, year, &FilingPeriod::Annual)
            .map_err(|error| read_error(F::FORM_CODE, error)),
        (None, None) => Ok(None),
    }
}

/// Penalties measured from the Calendar's deadline with the profile's EOPT
/// class; an open Draft shows today's values (the painted `prepare_penalties`).
pub(crate) fn finish<F: QueueableForm>(
    db: &Database,
    profile: &TaxpayerProfile,
    mut draft: F,
) -> Result<Value, String> {
    // A stored 1702RT's items 40, 41, 42 and 57, which this compute may
    // change (maintainer decisions: pre-2020 MCIT is 2% of gross; pre-2020
    // 1702RT computed like BIR).
    let stored = (F::FORM_CODE == "1702RT")
        .then(|| serde_json::to_value(&draft).ok())
        .flatten();
    if !F::penalty_items().is_empty() {
        draft.apply_penalty_profile(profile, &db.get_deadline_overrides());
        if draft.lifecycle().is_editable() {
            draft.compute();
        }
    }
    let mut opened = serde_json::to_value(draft).map_err(|error| error.to_string())?;
    rows_annual_corporate::mark_pre_2020_held(&mut opened, stored.as_ref());
    Ok(opened)
}

fn month_or(period: u8, fallback: u8) -> u8 {
    if (1..=12).contains(&period) {
        period
    } else {
        fallback
    }
}

/// An exact-key open or amend whose return is gone.
const NO_LONGER_STORED: &str =
    "That return is no longer stored. Open the form again from its period or New return.";

/// The draft each painted page opens for `(profile, year, period)`: the
/// stored one, else a new one from the profile. `fresh` (a Form library
/// sample) always builds the new one and reads no stored return.
pub fn load_draft(
    db: &Database,
    kind: AgentFormKind,
    profile: &TaxpayerProfile,
    year: u16,
    period: u8,
    fresh: bool,
    exact: Option<i64>,
) -> Result<Value, String> {
    use bir_core::forms::*;
    let tin = profile.tin.full();
    let tin = tin.as_str();
    let store = (!fresh).then_some(db);
    // Opened by its stored key, the return must still be stored: a miss is
    // an error, never another return of the period or a new one.
    let exact = exact.filter(|_| store.is_some());
    let queueable = match kind {
        AgentFormKind::Form1601C => {
            return out_of_line(|| {
                let month = period.clamp(1, 12);
                let draft = match store
                    .map(|db| db.get_1601c_draft(tin, year, month))
                    .transpose()
                    .map_err(|error| read_error("1601C", error))?
                    .flatten()
                {
                    Some(draft) => draft,
                    None if exact.is_some() => return Err(NO_LONGER_STORED.to_string()),
                    None => form_1601c::Form1601CDraft::new_unanswered_from_profile(
                        profile, year, month,
                    ),
                };
                serde_json::to_value(draft).map_err(|error| error.to_string())
            });
        }
        AgentFormKind::Form2551Q => {
            return out_of_line(|| {
                let quarter = period.clamp(1, 4);
                let mut draft = match store
                    .map(|db| db.get_2551q_draft(tin, year, quarter))
                    .transpose()
                    .map_err(|error| read_error("2551Q", error))?
                    .flatten()
                {
                    Some(draft) => draft,
                    None if exact.is_some() => return Err(NO_LONGER_STORED.to_string()),
                    None => form_2551q::Form2551QDraft::new_from_profile(profile, year, quarter),
                };
                draft.refresh_profile_context(profile);
                // A later quarter takes the Item 13 answer of its filed Q1
                // in this app, and is locked to it (`draft_locks::item_13`).
                if let Some(db) = store {
                    agent::draft_locks::item_13::refresh(db, &mut draft)
                        .map_err(|error| read_error("2551Q", error))?;
                }
                serde_json::to_value(draft).map_err(|error| error.to_string())
            });
        }
        AgentFormKind::Queueable(kind) => kind,
    };
    // The one stored return under `exact` (a transaction's `MMDD`, 2553's
    // quarter) rather than the latest of the year; none stored, a new one.
    if let (Some(key), Some(store)) = (exact, store)
        && queueable != QueueableKind::Form2550Q
    {
        let found = bir_core::with_queueable_kind!(queueable, F => out_of_line(|| {
            Ok::<_, String>(match stored::<F>(Some(store), tin, year, key)? {
                Some(found) => Some(finish(db, profile, found)?),
                None => None,
            })
        })?);
        return found.ok_or_else(|| NO_LONGER_STORED.to_string());
    }
    let column = i64::from(period);
    macro_rules! simple {
        ($ty:ty, $new:expr) => {
            out_of_line(|| {
                let draft: $ty = stored::<$ty>(store, tin, year, column)?.unwrap_or_else(|| $new);
                finish(db, profile, draft)
            })
        };
    }
    match queueable {
        QueueableKind::Form2550Q => out_of_line(|| {
            let quarter = period.clamp(1, 4);
            let draft = store
                .map(|db| {
                    db.get_form_draft::<form_2550q::Form2550QDraft>(
                        tin,
                        "2550Q",
                        year,
                        Some(quarter),
                    )
                })
                .transpose()
                .map_err(|error| read_error("2550Q", error))?
                .flatten();
            if draft.is_none() && exact.is_some() {
                return Err(NO_LONGER_STORED.to_string());
            }
            let mut draft = draft.unwrap_or_else(|| {
                form_2550q::Form2550QDraft::new_from_profile(profile, year, quarter)
            });
            bir_core::form_rules::prepare_form_2550q_live_row_identities(&mut draft)
                .map_err(|error| format!("the 2550Q draft's row identities are unsafe: {error}"))?;
            serde_json::to_value(draft).map_err(|error| error.to_string())
        }),
        QueueableKind::Form0605 => out_of_line(|| {
            type F = form_0605::Form0605Draft;
            let slot = period.max(1);
            let draft = match (stored::<F>(store, tin, year, i64::from(slot))?, store) {
                (Some(draft), _) => Some(draft),
                (None, Some(db)) => db
                    .get_form_draft_v2::<F>(
                        tin,
                        "0605",
                        year,
                        &FilingPeriod::OpenEnded(u32::from(slot)),
                    )
                    .map_err(|error| read_error("0605", error))?,
                (None, None) => None,
            }
            .unwrap_or_else(|| F::new_from_profile(profile, year, slot));
            finish(db, profile, draft)
        }),
        QueueableKind::Form0619E => simple!(
            form_0619e::Form0619EDraft,
            form_0619e::Form0619EDraft::new_from_profile(profile, year, period)
        ),
        QueueableKind::Form0619F => simple!(
            form_0619f::Form0619FDraft,
            form_0619f::Form0619FDraft::new_from_profile(profile, year, period)
        ),
        QueueableKind::Form1600PT => simple!(
            form_1600pt::Form1600PtDraft,
            form_1600pt::Form1600PtDraft::new_from_profile(profile, year, period.clamp(1, 12))
        ),
        QueueableKind::Form1600VT => simple!(
            form_1600vt::Form1600VtDraft,
            form_1600vt::Form1600VtDraft::new_from_profile(profile, year, period.clamp(1, 12))
        ),
        QueueableKind::Form1600WP => simple!(
            form_1600wp::Form1600WpDraft,
            form_1600wp::Form1600WpDraft::new_from_profile(profile, year, period.clamp(1, 12))
        ),
        QueueableKind::Form1601EQ => simple!(
            form_1601eq::Form1601EqDraft,
            form_1601eq::Form1601EqDraft::new_from_profile(profile, year, period.clamp(1, 4))
        ),
        QueueableKind::Form1601FQ => simple!(
            form_1601fq::Form1601FqDraft,
            form_1601fq::Form1601FqDraft::new_from_profile(profile, year, period.clamp(1, 4))
        ),
        QueueableKind::Form1602Q => simple!(
            form_1602q::Form1602QDraft,
            form_1602q::Form1602QDraft::new_from_profile(profile, year, period.clamp(1, 4))
        ),
        QueueableKind::Form1603Q => simple!(
            form_1603q::Form1603QDraft,
            form_1603q::Form1603QDraft::new_from_profile(profile, year, period.clamp(1, 4))
        ),
        QueueableKind::Form1604C => simple!(
            form_1604c::Form1604cDraft,
            form_1604c::Form1604cDraft::new_from_profile(profile, year)
        ),
        QueueableKind::Form1604E => simple!(
            form_1604e::Form1604eDraft,
            form_1604e::Form1604eDraft::new_from_profile(profile, year)
        ),
        QueueableKind::Form1604F => simple!(
            form_1604f::Form1604fDraft,
            form_1604f::Form1604fDraft::new_from_profile(profile, year)
        ),
        QueueableKind::Form1606 => simple!(
            form_1606::Form1606Draft,
            form_1606::Form1606Draft::new_from_profile(profile, year, u32::from(period.max(1)))
        ),
        QueueableKind::Form1700 => simple!(
            form_1700::Form1700Draft,
            form_1700::Form1700Draft::new_from_profile(profile, year)
        ),
        QueueableKind::Form1701 => out_of_line(|| {
            type F = form_1701::Form1701Draft;
            let draft = stored_annual::<F>(store, tin, year)?.unwrap_or_else(|| {
                let mut draft = F::new_from_profile(profile, year, 12);
                draft.recompute();
                draft
            });
            finish(db, profile, draft)
        }),
        QueueableKind::Form1701A => simple!(
            form_1701a::Form1701ADraft,
            form_1701a::Form1701ADraft::new_from_profile(profile, year)
        ),
        QueueableKind::Form1701MS => simple!(
            form_1701ms::Form1701MsDraft,
            form_1701ms::Form1701MsDraft::new_from_profile(profile, year)
        ),
        QueueableKind::Form1701Q => simple!(form_1701q::Form1701QDraft, {
            let mut draft =
                form_1701q::Form1701QDraft::new_from_profile(profile, year, period.clamp(1, 3));
            draft.recompute();
            draft
        }),
        QueueableKind::Form1702EX => simple!(
            form_1702ex::Form1702ExDraft,
            form_1702ex::Form1702ExDraft::new_from_profile(profile, year)
        ),
        QueueableKind::Form1702MX => out_of_line(|| {
            type F = form_1702mx::Form1702MXDraft;
            let draft = stored_annual::<F>(store, tin, year)?.unwrap_or_else(|| {
                let mut draft = F::new_from_profile(profile, year);
                draft.recompute();
                draft
            });
            finish(db, profile, draft)
        }),
        QueueableKind::Form1702Q => simple!(form_1702q::Form1702qDraft, {
            let quarter = if (1..=3).contains(&period) { period } else { 1 };
            form_1702q::Form1702qDraft::new_from_profile(profile, year, quarter)
        }),
        QueueableKind::Form1702RT => out_of_line(|| {
            type F = form_1702rt::Form1702RTDraft;
            let draft = stored_annual::<F>(store, tin, year)?.unwrap_or_else(|| {
                let mut draft = F::new_from_profile(profile, year, 12);
                draft.part_iv.item_40_income_tax_rate_percent = 30;
                draft.deduction_method = form_1702rt::Form1702RTDeductionMethod::Itemized;
                draft.recompute();
                draft
            });
            finish(db, profile, draft)
        }),
        QueueableKind::Form1706 => simple!(
            form_1706::Form1706Draft,
            form_1706::Form1706Draft::new_from_profile(profile, year, u32::from(period.max(1)))
        ),
        QueueableKind::Form1707 => simple!(
            form_1707::Form1707Draft,
            form_1707::Form1707Draft::new_from_profile(profile, year, u32::from(period.max(1)))
        ),
        QueueableKind::Form1707A => simple!(
            form_1707a::Form1707ADraft,
            form_1707a::Form1707ADraft::new_from_profile(profile, year, u32::from(period.max(1)))
        ),
        QueueableKind::Form1800 => out_of_line(|| {
            type F = form_1800::Form1800Draft;
            let mut draft = stored::<F>(store, tin, year, column)?
                .unwrap_or_else(|| F::new_from_profile(profile, year, u32::from(period.max(1))));
            // A TIN fixed in the profile reaches a still-editable draft.
            if draft.lifecycle().is_editable() {
                draft.tin = tin.to_string();
            }
            finish(db, profile, draft)
        }),
        QueueableKind::Form1801 => out_of_line(|| {
            type F = form_1801::Form1801Draft;
            let mut draft = stored::<F>(store, tin, year, column)?
                .unwrap_or_else(|| F::new_from_profile(profile, year, u32::from(period.max(1))));
            if draft.lifecycle().is_editable() {
                draft.tin = tin.to_string();
            }
            finish(db, profile, draft)
        }),
        QueueableKind::Form2000 => simple!(
            form_2000::Form2000Draft,
            form_2000::Form2000Draft::new_from_profile(profile, year, period.clamp(1, 12))
        ),
        QueueableKind::Form2000OT => out_of_line(|| {
            // One return per transaction date (`MMDD`): this year's latest
            // editable draft, else a new transaction.
            type F = form_2000ot::Form2000OTDraft;
            let draft = latest::<F>(store, tin, year, mmdd_keys(0..=12, 0..=31), |draft| {
                draft.lifecycle().is_editable()
            })?
            .unwrap_or_else(|| F::new_from_profile(profile, year));
            finish(db, profile, draft)
        }),
        QueueableKind::Form2200A => simple!(
            form_2200a::Form2200ADraft,
            form_2200a::Form2200ADraft::new_from_profile(profile, year, period)
        ),
        QueueableKind::Form2200AN => out_of_line(|| {
            type F = form_2200an::Form2200ANDraft;
            let month = i64::from(period.clamp(1, 12));
            let draft = latest::<F>(store, tin, year, mmdd_keys(month..=month, 0..=31), |_| true)?
                .unwrap_or_else(|| F::new_from_profile(profile, year, period));
            finish(db, profile, draft)
        }),
        QueueableKind::Form2200C => out_of_line(|| {
            type F = form_2200c::Form2200CDraft;
            let months = if (1..=12).contains(&period) {
                i64::from(period)..=i64::from(period)
            } else {
                1..=12
            };
            let draft = latest::<F>(store, tin, year, mmdd_keys(months, 0..=31), |_| true)?
                .unwrap_or_else(|| F::new_for_month(profile, year, period));
            finish(db, profile, draft)
        }),
        QueueableKind::Form2200M => simple!(
            form_2200m::Form2200MDraft,
            form_2200m::Form2200MDraft::new_from_profile(profile, year, period)
        ),
        QueueableKind::Form2200P => simple!(
            form_2200p::Form2200PDraft,
            form_2200p::Form2200PDraft::new_from_profile(profile, year, period)
        ),
        QueueableKind::Form2200S => out_of_line(|| {
            type F = form_2200s::Form2200SDraft;
            let month = i64::from(period.clamp(1, 12));
            let draft = latest::<F>(store, tin, year, mmdd_keys(month..=month, 0..=31), |_| true)?
                .unwrap_or_else(|| F::new_from_profile(profile, year, period));
            finish(db, profile, draft)
        }),
        QueueableKind::Form2200T => simple!(
            form_2200t::Form2200TDraft,
            form_2200t::Form2200TDraft::new_from_profile(profile, year, period)
        ),
        QueueableKind::Form2550M => simple!(
            form_2550m::Form2550MDraft,
            form_2550m::Form2550MDraft::new_from_profile(profile, year, month_or(period, 1))
        ),
        QueueableKind::Form2552 => out_of_line(|| {
            // Keyed by its Item 1 date: this year's latest return still in
            // progress (month/day 0 is a blank component), else a new one.
            type F = form_2552::Form2552Draft;
            let draft = latest::<F>(store, tin, year, mmdd_keys(0..=12, 0..=31), |draft| {
                !matches!(
                    draft.lifecycle().status,
                    FilingStatus::Confirmed | FilingStatus::Paid
                )
            })?
            .unwrap_or_else(|| F::new_from_profile(profile, year, 0, 0));
            finish(db, profile, draft)
        }),
        QueueableKind::Form2553 => out_of_line(|| {
            // The return names its own quarter (Item 3): this year's latest.
            type F = form_2553::Form2553Draft;
            let quarter = if (1..=4).contains(&period) { period } else { 0 };
            let draft = latest::<F>(store, tin, year, 1..=4, |_| true)?
                .unwrap_or_else(|| F::new_from_profile(profile, year, quarter));
            finish(db, profile, draft)
        }),
    }
}

/// Run `run` in a frame of its own. A dispatcher over every form calls
/// each form's arm through this, so in a debug build (no stack colouring)
/// its own frame holds only the arm's result, not every form's typed draft
/// at once; each arm (each closure type) gets its own out-of-line copy.
#[inline(never)]
pub(crate) fn out_of_line<T>(run: impl FnOnce() -> T) -> T {
    run()
}

/// `MMDD` period keys for every month and day in the ranges.
fn mmdd_keys(
    months: std::ops::RangeInclusive<i64>,
    days: std::ops::RangeInclusive<i64>,
) -> impl Iterator<Item = i64> {
    months.flat_map(move |month| days.clone().map(move |day| month * 100 + day))
}

// ------------------------------------------------------- draft evaluation

// The effective lock map and its profile-box machinery moved core-side in
// PR 15 (decision P4-19): `agent::locks`, `agent::FromProfile`,
// `agent::is_profile_box`, `agent::profile_blank`, `agent::profile_keys`
// and `agent::profile_edit_keys` are the one computation `agent::fill`
// also reads, so the assistant refuses exactly the keys this page locks.
// PR 17 moved the draft-dependent layer over it too
// (`agent::draft_locks`, `agent::live_locks`: the row families' relocks
// and the penalty group locks, with the page's penalty groups pinned from
// this page's schema). What stays here is the page's UX around them: the
// penalties Edit (`unlocked`), the lock notes, notices and waits; the
// page's own writes never consult the draft layer.

/// Where a draft keeps `field` (`profile_edits`, `profile_baseline`): at
/// its top level. Every generic draft flattens its lifecycle there, and
/// 1601C and 2551Q keep the field at the top level themselves; only a draft
/// that nests its lifecycle under `lifecycle` (none today) keeps it there.
fn lifecycle_pointer(draft: &Value, field: &str) -> String {
    if draft["lifecycle"].is_object() {
        format!("/lifecycle/{field}")
    } else {
        format!("/{field}")
    }
}

fn profile_edits_pointer(draft: &Value) -> String {
    lifecycle_pointer(draft, "profile_edits")
}

/// The profile boxes the filer edited on this return.
fn profile_edits(draft: &Value) -> BTreeSet<String> {
    draft
        .pointer(&profile_edits_pointer(draft))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|key| key.as_str().map(str::to_string))
        .collect()
}

/// Record that the filer edited profile box `key` on this return.
fn mark_profile_edit(draft: &mut Value, key: &str) {
    let mut keys = profile_edits(draft);
    if keys.insert(key.to_string()) {
        let pointer = profile_edits_pointer(draft);
        set_draft_path(draft, &pointer, json!(keys));
    }
}

/// Which draft the host is talking about: form, TIN and the draft's
/// `created_at`. Every draft the host builds gets its own `created_at`, and
/// every save keeps it, so a never-saved sample and the real return it
/// resembles are two drafts. `None` for a draft without `created_at`: it
/// gets no typed state at all and never shares a key with another.
///
/// Known limit: `created_at` arrives in the client's draft JSON like every
/// other field, so a crafted payload could reuse another draft's. A
/// host-owned draft id would close that; it is future work.
type DraftKey = (String, String, String);

fn draft_key(kind: AgentFormKind, draft: &Value) -> Option<DraftKey> {
    let created = created_at(draft).filter(|created| !created.is_empty())?;
    Some((
        kind.form_code().to_string(),
        draft["tin"].as_str().unwrap_or_default().to_string(),
        created.to_string(),
    ))
}

thread_local! {
    /// The trigger fields this session's typed writes wrote, per draft
    /// (`mark_trigger_date`).
    static TYPED_PARTS: std::cell::RefCell<BTreeMap<DraftKey, BTreeSet<String>>> =
        const { std::cell::RefCell::new(BTreeMap::new()) };
    /// The trigger fields a stored draft had typed when it was opened
    /// (its `trigger_parts_typed`; every field if it was dated), each with
    /// the value it held: such a field still counts while it holds that
    /// value (`seed_typed_parts`).
    static SEEDED_PARTS: std::cell::RefCell<BTreeMap<DraftKey, BTreeMap<String, Value>>> =
        const { std::cell::RefCell::new(BTreeMap::new()) };
}

/// An offer: the sample's [`DraftKey`], the year and the `MMDD` key.
type Offer = (DraftKey, u16, i64);

/// The `MMDD` keys `screen_form_sample_period` offered from a day the filer
/// typed, per sample draft. `open_screen_form` spends one once its whole
/// open (the page's JSON included) has succeeded, to date the new return it
/// starts. Process-wide, not per thread: the open's last step may run on
/// another thread. Every key names its sample's own `created_at`, so two
/// samples never share an offer.
fn issued_offers() -> std::sync::MutexGuard<'static, BTreeSet<Offer>> {
    static OFFERS: std::sync::Mutex<BTreeSet<Offer>> = std::sync::Mutex::new(BTreeSet::new());
    OFFERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The trigger fields box `key` writes (one matcher:
/// `event_trigger::trigger_field_of`).
fn trigger_fields_of_box(kind: AgentFormKind, key: &str) -> BTreeSet<&'static str> {
    bound_paths(kind.definition(), key)
        .iter()
        .filter_map(|path| bir_core::forms::event_trigger::trigger_field_of(kind.form_code(), path))
        .collect()
}

/// The trigger fields the return's identity fixes
/// (`event_trigger::identity_trigger_fields`).
fn identity_trigger_fields(kind: AgentFormKind) -> BTreeSet<&'static str> {
    bir_core::forms::event_trigger::identity_trigger_fields(kind.form_code())
}

/// A new draft the page builds for a pre-filled form follows the
/// typed-trigger model (decision P5-7): mark it at creation. A stored row is
/// never marked here.
fn mark_typed_trigger_model(kind: AgentFormKind, draft: &mut Value) {
    if bir_core::forms::event_trigger::PREFILLED_TRIGGER_FORMS.contains(&kind.form_code())
        && draft["id"].is_null()
    {
        let pointer = lifecycle_pointer(draft, "trigger_date_model");
        set_draft_path(draft, &pointer, json!(true));
    }
}

/// A trigger field holds no value (0, empty, null): cleared.
fn is_blank_trigger(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::String(text)) => text.trim().is_empty(),
        Some(Value::Object(object)) => object.values().all(|part| is_blank_trigger(Some(part))),
        Some(_) => false,
    }
}

/// The parts a stored row had typed: its `trigger_parts_typed`, and every
/// trigger field if it was dated.
fn stored_typed_parts(kind: AgentFormKind, stored: &Value) -> BTreeSet<String> {
    let fields = bir_core::forms::event_trigger::trigger_paths(kind.form_code());
    let mut parts: BTreeSet<String> = stored["trigger_parts_typed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|part| fields.contains(part))
        .map(str::to_string)
        .collect();
    if stored["trigger_date_entered"] == true {
        parts.extend(fields.iter().map(|field| field.to_string()));
    }
    parts
}

/// The parts of `draft` that count as typed: this session's typed writes,
/// and the parts a stored row had typed (`earlier`, each with its stored
/// value) that still hold that value. A blank field never counts.
fn counted_parts(
    kind: AgentFormKind,
    draft: &Value,
    session: &BTreeSet<String>,
    earlier: &BTreeMap<String, Value>,
) -> BTreeSet<String> {
    bir_core::forms::event_trigger::trigger_paths(kind.form_code())
        .iter()
        .filter(|field| !is_blank_trigger(draft.get(**field)))
        .filter(|field| {
            session.contains(**field)
                || earlier
                    .get(**field)
                    .is_some_and(|value| draft.get(**field) == Some(value))
        })
        .map(|field| field.to_string())
        .collect()
}

/// Set (`Some`) or remove (`None`) one lifecycle field of `draft`.
fn set_lifecycle_field(draft: &mut Value, field: &str, value: Option<Value>) {
    let pointer = lifecycle_pointer(draft, field);
    match value {
        Some(value) => set_draft_path(draft, &pointer, value),
        None => {
            if let Some((parent, leaf)) = pointer.rsplit_once('/')
                && let Some(Value::Object(object)) = draft.pointer_mut(parent)
            {
                object.remove(leaf);
            }
        }
    }
}

/// Write the host's record of `draft`'s typed parts: `trigger_parts_typed`
/// (removed when empty) and `trigger_date_entered`, set only once the parts
/// date the return (`event_trigger::parts_complete`).
fn write_typed_state(kind: AgentFormKind, draft: &mut Value, parts: &BTreeSet<String>) {
    let entered = bir_core::forms::event_trigger::parts_complete(kind.form_code(), parts);
    set_lifecycle_field(
        draft,
        "trigger_parts_typed",
        (!parts.is_empty()).then(|| json!(parts.iter().collect::<Vec<_>>())),
    );
    set_lifecycle_field(draft, "trigger_date_entered", entered.then(|| json!(true)));
}

/// Remember, for this session, the parts a stored draft had typed (see
/// SEEDED_PARTS), so a part edited after a restart completes the date. A
/// stored row with none clears any earlier seed, so no stale one survives.
fn seed_typed_parts(kind: AgentFormKind, stored: &Value) {
    let Some(id) = draft_key(kind, stored) else {
        return;
    };
    let seeded: BTreeMap<String, Value> = stored_typed_parts(kind, stored)
        .into_iter()
        .filter_map(|part| stored.get(&part).cloned().map(|value| (part, value)))
        .collect();
    SEEDED_PARTS.with(|map| {
        let mut map = map.borrow_mut();
        if seeded.is_empty() {
            map.remove(&id);
        } else {
            map.insert(id, seeded);
        }
    });
}

/// Seed an amendment with its filed return's typed parts: every trigger
/// field when the filed return left Draft (it filed that date), else its
/// recorded parts, each with the filed value; then record the amendment's
/// own state from them.
fn seed_amendment_parts(kind: AgentFormKind, filed: &Value, amended: &mut Value) {
    let Some(id) = draft_key(kind, amended) else {
        return;
    };
    let fields = bir_core::forms::event_trigger::trigger_paths(kind.form_code());
    let parts: BTreeSet<String> = if filed["status"] != "Draft" {
        fields.iter().map(|field| field.to_string()).collect()
    } else {
        stored_typed_parts(kind, filed)
    };
    let seeded: BTreeMap<String, Value> = parts
        .into_iter()
        .filter_map(|part| filed.get(&part).cloned().map(|value| (part, value)))
        .collect();
    if seeded.is_empty() {
        // As `seed_typed_parts` does for a stored row: the filed return
        // typed nothing, so no seed from an earlier open of this key may
        // survive, and the amendment carries no typed state of its own.
        SEEDED_PARTS.with(|map| map.borrow_mut().remove(&id));
        write_typed_state(kind, amended, &BTreeSet::new());
        return;
    }
    let session = TYPED_PARTS.with(|map| map.borrow().get(&id).cloned().unwrap_or_default());
    let counted = counted_parts(kind, amended, &session, &seeded);
    SEEDED_PARTS.with(|map| map.borrow_mut().insert(id, seeded));
    write_typed_state(kind, amended, &counted);
}

/// Record that the filer wrote part of this as-needed return's trigger
/// date (its removal, withholding, sale or transaction date, decision D8c)
/// when box `key` writes one of the form's trigger fields; a write that
/// clears the field takes it out again. The return is dated
/// (`trigger_date_entered`) only once the parts that count date it
/// ([`counted_parts`], [`write_typed_state`]): a part left as the
/// constructor pre-filled it (today, or January 1) is not the filer's date.
fn mark_trigger_date(kind: AgentFormKind, draft: &mut Value, key: &str) {
    let written = trigger_fields_of_box(kind, key);
    if written.is_empty() {
        return;
    }
    let Some(id) = draft_key(kind, draft) else {
        return;
    };
    let session = TYPED_PARTS.with(|parts| {
        let mut parts = parts.borrow_mut();
        let typed = parts.entry(id.clone()).or_default();
        for field in &written {
            if is_blank_trigger(draft.get(*field)) {
                typed.remove(*field);
            } else {
                typed.insert(field.to_string());
            }
        }
        typed.clone()
    });
    let earlier = SEEDED_PARTS.with(|map| map.borrow().get(&id).cloned().unwrap_or_default());
    let counted = counted_parts(kind, draft, &session, &earlier);
    write_typed_state(kind, draft, &counted);
}

/// The one save an open performs when stored bytes still hold a dormant
/// gated value. It is deliberately the ordinary guarded save path: a stored
/// filed/queued return is refused, and trigger-date forms keep their typed
/// date state through `settle_trigger_flag` before `save_draft` recomputes
/// and records the clearing atomically.
fn save_open_gate_migration(
    db: &Database,
    kind: AgentFormKind,
    draft: &mut Value,
) -> Result<(), String> {
    refuse_replacing_a_stored_return(db, kind, draft)
        .and_then(|()| settle_trigger_flag(db, kind, draft))
        .and_then(|()| {
            let incoming = draft["id"]
                .as_i64()
                .and_then(|id| db.draft_summary_and_json(id).ok().flatten())
                .and_then(|(_, data_json)| serde_json::from_str::<Value>(&data_json).ok())
                .unwrap_or_else(|| draft.clone());
            agent::save_draft_with_clearance_context(kind, db, draft, incoming, BTreeSet::new())
                .map(|_| ())
        })
}

/// Before any write of a client's draft (save, queue, cancel, a followed
/// save): `trigger_date_model`, `trigger_parts_typed` and
/// `trigger_date_entered` are what the host knows, never what the client
/// sent.
/// - `trigger_date_model` is the stored row's marker; only a creator (a
///   new row of a pre-filled form) sets it. A client can neither add it to
///   a row that has none nor clear it from a row that has it.
/// - No trigger write this session (an unrelated save): the stored row's
///   two typed fields are written back exactly as stored (a legacy row
///   gains no `trigger_parts_typed`), while the draft is that row and its
///   trigger fields hold their stored values.
/// - Otherwise the parts that count are the stored row's typed parts (read
///   from the database, kept while they hold their stored value) and this
///   session's typed writes; the flag follows from them.
///
/// A form without a trigger date, or a draft without `created_at`, stores
/// neither field, so no client value is ever stored.
fn settle_trigger_flag(
    db: &Database,
    kind: AgentFormKind,
    draft: &mut Value,
) -> Result<(), String> {
    let fields = bir_core::forms::event_trigger::trigger_paths(kind.form_code());
    let Some(id) = draft_key(kind, draft).filter(|_| !fields.is_empty()) else {
        write_typed_state(kind, draft, &BTreeSet::new());
        set_lifecycle_field(draft, "trigger_date_model", None);
        return Ok(());
    };
    let stored = stored_return(db, kind, draft)?
        .filter(|stored| draft_key(kind, stored).as_ref() == Some(&id));
    // The marker is host state like the typed record beside it: the stored
    // row's when there is one, a creator's `true` on a new pre-filled row.
    let marker = match &stored {
        Some(stored) => stored.get("trigger_date_model").cloned(),
        None => bir_core::forms::event_trigger::PREFILLED_TRIGGER_FORMS
            .contains(&kind.form_code())
            .then(|| json!(true)),
    };
    set_lifecycle_field(draft, "trigger_date_model", marker);
    let session = TYPED_PARTS.with(|parts| parts.borrow().get(&id).cloned());
    if session.is_none()
        && let Some(stored) = &stored
        && fields
            .iter()
            .all(|field| stored.get(*field) == draft.get(*field))
    {
        for field in ["trigger_parts_typed", "trigger_date_entered"] {
            set_lifecycle_field(draft, field, stored.get(field).cloned());
        }
        return Ok(());
    }
    // The host's own seeds count too (an amendment seeded from its filed
    // return, `screen_form_amend`), then the stored row's.
    let mut earlier: BTreeMap<String, Value> =
        SEEDED_PARTS.with(|map| map.borrow().get(&id).cloned().unwrap_or_default());
    if let Some(stored) = &stored {
        earlier.extend(
            stored_typed_parts(kind, stored)
                .into_iter()
                .filter_map(|part| stored.get(&part).cloned().map(|value| (part, value))),
        );
    }
    let counted = counted_parts(kind, draft, &session.unwrap_or_default(), &earlier);
    write_typed_state(kind, draft, &counted);
    Ok(())
}

/// The record `draft`'s penalty resolution stands on: its typed-state
/// fields and the Calendar period each penalty item resolves from (a typed
/// transaction date moves it). `None` for a form without penalty items.
fn penalty_signature(kind: AgentFormKind, draft: &Value) -> Option<Value> {
    let AgentFormKind::Queueable(queueable) = kind else {
        return None;
    };
    bir_core::with_queueable_kind!(queueable, F => {
        if F::penalty_items().is_empty() {
            return None;
        }
        let typed: F = serde_json::from_value(draft.clone()).ok()?;
        Some(json!({
            "entered": typed.lifecycle().trigger_date_entered,
            "parts": typed.lifecycle().trigger_parts_typed,
            "periods": F::penalty_items()
                .iter()
                .map(|items| (items.deadline_period)(&typed))
                .collect::<Vec<_>>(),
        }))
    })
}

/// Resolve `draft`'s penalty inputs from the profile and the Calendar the
/// way its page's open does (`finish` → `apply_penalty_profile`), so a
/// fill that moved its trigger record — or a draft a save or queue cannot
/// trust — never keeps the due date an older state resolved (decision
/// P5-9). A failed resolution leaves the draft as it is.
fn reapply_penalty_context(
    db: &Database,
    kind: AgentFormKind,
    draft: &mut Value,
) -> Result<(), String> {
    let Some(tin) = draft["tin"].as_str().map(str::to_string) else {
        return Ok(());
    };
    let Ok(year) = agent::identity(kind, draft).map(|identity| identity.taxable_year) else {
        return Ok(());
    };
    let Some(profile) = db
        .get_profile_for_year(&tin, year)
        .map_err(|error| error.to_string())?
    else {
        return Ok(());
    };
    let overrides = db.get_deadline_overrides();
    bir_core::forms::agent::apply_penalty_profile(kind, draft, &profile, &overrides)
}

/// How a profile note names a box's two values.
#[derive(Clone, Copy)]
enum NoteStyle {
    /// It followed the profile: "RDO 050 → 043".
    Followed,
    /// It differs from the profile, which was not applied: "RDO 039
    /// (profile 043)".
    Differs,
    /// A filed return keeps what was filed while the profile moved on:
    /// "RDO 039 (profile now 043)".
    Filed,
}

/// How a profile box reads in a note at the top of a draft: its item's
/// caption without the parenthetical or a trailing "code" ("RDO Code"
/// reads "RDO"), and what the page shows (`before`) and what the profile
/// gives (`after`).
fn profile_change_note(
    code: &str,
    key: &str,
    before: &Value,
    after: &Value,
    style: NoteStyle,
) -> Option<String> {
    let form = schema_entry(code)?;
    let (item, field) = form["parts"]
        .as_array()?
        .iter()
        .flat_map(|part| part["items"].as_array().into_iter().flatten())
        .find_map(|item| {
            item["f"]
                .as_array()?
                .iter()
                .find(|field| field["k"] == key)
                .map(|field| (item, field))
        })?;
    let caption = item["l"].as_str().unwrap_or_default();
    let caption = caption.split(" (").next().unwrap_or(caption).trim();
    let caption = caption
        .strip_suffix(" Code")
        .or_else(|| caption.strip_suffix(" code"))
        .unwrap_or(caption);
    let text = |values: &Value| values[key].as_str().unwrap_or_default().trim().to_string();
    let (was, now) = (text(before), text(after));
    if matches!(field["t"].as_str(), Some("radio" | "chk")) {
        // A radio reads as the choice it moved to.
        if now != "true" {
            return None;
        }
        let picked = field["l"].as_str().unwrap_or(key);
        return Some(match style {
            NoteStyle::Followed => format!("{caption} → {picked}"),
            NoteStyle::Differs => format!("{caption} (profile {picked})"),
            NoteStyle::Filed => format!("{caption} (profile now {picked})"),
        });
    }
    let shown = |text: &str| {
        if text.is_empty() {
            "blank".to_string()
        } else {
            text.to_string()
        }
    };
    Some(match style {
        NoteStyle::Followed => format!("{caption} {} → {}", shown(&was), shown(&now)),
        NoteStyle::Differs => format!("{caption} {} (profile {})", shown(&was), shown(&now)),
        NoteStyle::Filed => format!("{caption} {} (profile now {})", shown(&was), shown(&now)),
    })
}

/// The draft fields the form's profile boxes write (period fields aside).
fn profile_paths(kind: AgentFormKind) -> BTreeSet<&'static str> {
    let def = kind.definition();
    def.boxes
        .iter()
        .filter(|entry| agent::is_profile_box(def, entry))
        .flat_map(|entry| bound_paths(def, &entry.key))
        .filter(|path| !is_period_path(path))
        .collect()
}

/// What the profile makes in each of those fields (`from_profile`: the
/// draft the profile alone builds): a draft's `profile_baseline`.
/// The draft fields the year's facts fill follow too
/// ([`fact_asks::fact_fields`]: a birth date, an ATC, a withholding
/// agent's category).
fn profile_values(kind: AgentFormKind, from_profile: &Value) -> Map<String, Value> {
    profile_paths(kind)
        .into_iter()
        .chain(fact_asks::fact_fields(kind))
        .filter_map(|path| Some((path.to_string(), from_profile.pointer(path)?.clone())))
        .collect()
}

/// Whether a Draft records the profile values its boxes were built from.
fn has_profile_baseline(draft: &Value) -> bool {
    draft
        .pointer(&lifecycle_pointer(draft, "profile_baseline"))
        .and_then(Value::as_object)
        .is_some_and(|baseline| !baseline.is_empty())
}

/// Record what the profile makes now as the draft's baseline (in the draft
/// only: the next save keeps it).
fn set_profile_baseline(kind: AgentFormKind, draft: &mut Value, from_profile: &Value) {
    let values = profile_values(kind, from_profile);
    if !values.is_empty() {
        let pointer = lifecycle_pointer(draft, "profile_baseline");
        set_draft_path(draft, &pointer, Value::Object(values));
    }
}

/// The form's profile boxes (their keys).
fn profile_box_keys(kind: AgentFormKind) -> Vec<&'static String> {
    let def = kind.definition();
    def.boxes
        .iter()
        .filter(|entry| agent::is_profile_box(def, entry))
        .map(|entry| &entry.key)
        .collect()
}

/// The boxes a profile note may name: the profile boxes, and the boxes
/// that show a draft field a fact fills ([`fact_asks::fact_fields`]).
fn followed_box_keys(kind: AgentFormKind) -> Vec<&'static String> {
    let def = kind.definition();
    let facts = fact_asks::fact_fields(kind);
    let mut keys = profile_box_keys(kind);
    for entry in &def.boxes {
        if !keys.contains(&&entry.key)
            && bound_paths(def, &entry.key)
                .iter()
                .any(|path| facts.contains(path))
        {
            keys.push(&entry.key);
        }
    }
    keys
}

/// The draft fields of the profile boxes the filer edited on this return
/// (`profile_edits`; a pooled address and a radio group count as one box).
fn edited_profile_paths(kind: AgentFormKind, draft: &Value) -> BTreeSet<&'static str> {
    let def = kind.definition();
    let edits = profile_edits(draft);
    let pools = combs::pools(kind.form_code());
    let edited = |key: &str| {
        edits.contains(key)
            || pools.values().any(|pool| {
                pool.keys.iter().any(|k| k == key) && pool.keys.iter().any(|k| edits.contains(k))
            })
            || def.box_def(key).is_some_and(|entry| {
                entry.group.as_deref().is_some_and(|group| {
                    edits.contains(group)
                        || def
                            .box_def(group)
                            .is_some_and(|group| group.members.iter().any(|m| edits.contains(m)))
                })
            })
    };
    profile_box_keys(kind)
        .into_iter()
        .filter(|key| edited(key))
        .flat_map(|key| bound_paths(def, key))
        .collect()
}

/// The profile notes for `before` -> `after`, one per box whose shown
/// value differs, in `style`.
fn profile_notes(
    kind: AgentFormKind,
    before: &Value,
    after: &Value,
    style: NoteStyle,
) -> Result<Vec<String>, String> {
    let code = kind.form_code();
    let mut before = before.clone();
    agent::compute(kind, &mut before)?;
    let before = values_json(kind, &before)?;
    let mut after = after.clone();
    agent::compute(kind, &mut after)?;
    let after = values_json(kind, &after)?;
    let mut notes: Vec<String> = Vec::new();
    for key in followed_box_keys(kind) {
        if before[key.as_str()] == after[key.as_str()] {
            continue;
        }
        if let Some(note) = profile_change_note(code, key, &before, &after, style)
            && !notes.contains(&note)
        {
            notes.push(note);
        }
    }
    Ok(notes)
}

/// The draft with every profile box the filer did not edit set to what the
/// profile makes now (`from_profile`), and whether any value changed.
/// A draft field a fact fills is the filer's own once it holds anything
/// but what the profile made (its baseline), or anything at all with no
/// baseline: it is never replaced.
fn with_profile_values(kind: AgentFormKind, draft: &Value, from_profile: &Value) -> (Value, bool) {
    let kept = edited_profile_paths(kind, draft);
    let now = profile_values(kind, from_profile);
    let facts = fact_asks::fact_fields(kind);
    let baseline = draft
        .pointer(&lifecycle_pointer(draft, "profile_baseline"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut next = draft.clone();
    let mut moved = false;
    for (path, want) in now.iter().filter(|(path, _)| !kept.contains(path.as_str())) {
        if facts.contains(path.as_str()) {
            let here = next.pointer(path);
            let untouched = match baseline.get(path) {
                Some(was) => here == Some(was),
                None => here.is_none_or(|value| {
                    value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty())
                }),
            };
            if !untouched {
                continue;
            }
        }
        if next.pointer(path) != Some(want) {
            set_draft_path(&mut next, path, want.clone());
            moved = true;
        }
    }
    (next, moved)
}

/// A Draft with no baseline (saved before baselines existed, or reverted
/// to Draft: an amended copy, a cancelled queue) is never changed on open.
/// Its profile boxes that differ from the profile now, and that the filer
/// did not edit on it, are only listed ("RDO 039 (profile 043)"), for the
/// page's "Use profile values"; the profile as it is now becomes its
/// baseline (in the draft: the next save keeps it, so an open writes
/// nothing). Nothing for a draft that has a baseline or left Draft.
fn profile_differs(
    kind: AgentFormKind,
    draft: &mut Value,
    from_profile: &Value,
) -> Result<Vec<String>, String> {
    if agent::identity(kind, draft)?.status != FilingStatus::Draft || has_profile_baseline(draft) {
        return Ok(Vec::new());
    }
    let (applied, moved) = with_profile_values(kind, draft, from_profile);
    let notes = if moved {
        profile_notes(kind, draft, &applied, NoteStyle::Differs)?
    } else {
        Vec::new()
    };
    set_profile_baseline(kind, draft, from_profile);
    Ok(notes)
}

/// "Use profile values": every profile box the filer did not edit takes
/// what the profile makes now, and the profile becomes the baseline, so
/// those boxes follow later changes too.
fn use_profile_values(
    kind: AgentFormKind,
    draft: &mut Value,
    from_profile: &Value,
) -> Result<(), String> {
    let (applied, _) = with_profile_values(kind, draft, from_profile);
    *draft = applied;
    set_profile_baseline(kind, draft, from_profile);
    Ok(())
}

/// A Draft follows a later change of the tax profile in every profile box
/// the filer did not edit on it (`profile_edits`). The draft keeps the
/// profile values its boxes were built from (`profile_baseline`); a box
/// takes the profile's new value (`from_profile`, what the profile alone
/// makes now) only when the profile changed since that baseline AND the
/// box still holds the baseline value, so a value typed or written by any
/// writer that differs from the profile is never replaced. A draft with no
/// baseline is left to [`profile_differs`]. Returns what changed, in the
/// filer's words, for the note at the top of the page ("RDO 050 → 043"),
/// with the baseline moved to the profile as it is now; `None` when no
/// box moved (the baseline is then only moved in the draft, kept by its
/// next save), always on a return that left Draft. The profile is only
/// read, never written.
fn follow_profile(
    kind: AgentFormKind,
    draft: &mut Value,
    from_profile: &Value,
) -> Result<Option<Vec<String>>, String> {
    if agent::identity(kind, draft)?.status != FilingStatus::Draft || !has_profile_baseline(draft) {
        return Ok(None);
    }
    let kept = edited_profile_paths(kind, draft);
    let pointer = lifecycle_pointer(draft, "profile_baseline");
    let baseline = draft
        .pointer(&pointer)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let now = profile_values(kind, from_profile);
    let mut next = draft.clone();
    let mut moved = false;
    for (path, want) in now.iter().filter(|(path, _)| !kept.contains(path.as_str())) {
        let Some(was) = baseline.get(path) else {
            continue;
        };
        if want != was && next.pointer(path) == Some(was) {
            set_draft_path(&mut next, path, want.clone());
            moved = true;
        }
    }
    set_draft_path(&mut next, &pointer, Value::Object(now));
    if !moved {
        *draft = next;
        return Ok(None);
    }
    let notes = profile_notes(kind, draft, &next, NoteStyle::Followed)?;
    *draft = next;
    Ok(Some(notes))
}

/// Every on-screen key that repeats an official control id, bound or not,
/// with that official key. A bound one (2551Q's Item 11 email, keyed
/// `txtEmail#occurrence-1`) writes its draft field like any box; the field
/// map still writes the value once, under the official key, so the page
/// shows it from there.
fn occurrence_keys(kind: AgentFormKind) -> Vec<(&'static String, &'static str)> {
    schema_keys(kind.form_code())
        .iter()
        .filter_map(|key| {
            key.split_once("#occurrence-")
                .map(|(official, _)| (key, official))
        })
        .collect()
}

/// A validation error with the schema keys it names: a radio item's group
/// box becomes its radios, since the page binds each radio by its own key.
/// The page keys a message's field names, in the bindings' order.
fn message_keys(kind: AgentFormKind, field: &str, on_screen: &BTreeSet<String>) -> Vec<String> {
    let def = kind.definition();
    let mut keys: Vec<String> = Vec::new();
    for key in agent::error_keys(kind, field) {
        match def.box_def(&key) {
            Some(entry) if entry.radio_group => keys.extend(entry.members.iter().cloned()),
            _ => keys.push(key),
        }
    }
    // A 2550M schedule row has no draft binding of its own.
    keys.extend(rows_2550m::error_keys(kind, field));
    // 1800/1801 boxes the host writes (PR 10, rows_donor_estate.rs).
    keys.extend(rows_donor_estate::error_keys(kind, field));
    // A penalty item's message names the model's field.
    if keys.is_empty() {
        keys.extend(penalties::error_keys(kind, field));
    }
    // Keys the page cannot bind (not in the schema) are dropped;
    // the error still carries its field and message.
    let mut seen = BTreeSet::new();
    keys.retain(|key| on_screen.contains(key) && seen.insert(key.clone()));
    keys
}

fn errors_json(kind: AgentFormKind, errors: &[(String, String)]) -> Value {
    let on_screen = schema_keys(kind.form_code());
    Value::Array(
        errors
            .iter()
            .map(|(field, message)| {
                let mut keys = message_keys(kind, field, on_screen);
                rows_as_needed::order_error_keys(kind, &mut keys);
                // The printed item numbers where BIR's message names its
                // program's own (decision D6; PR 9's, PR 10's and PR 11's forms).
                let message = rows_as_needed::printed_message(kind, message)
                    .or_else(|| rows_donor_estate::printed_message(kind, message))
                    .or_else(|| rows_excise::printed_message(kind, message))
                    .unwrap_or(message);
                // The annual individual returns draw a message under the
                // item it cites (PR 7, rows_annual_individual.rs).
                rows_annual_individual::cited_keys(kind, message, &mut keys);
                json!({"field": field, "message": message, "keys": keys})
            })
            .collect(),
    )
}

/// Every box as official key -> string, plus each duplicate occurrence the
/// page shows (`txtEmail#occurrence-1`) with its official key's value.
fn values_json(kind: AgentFormKind, draft: &Value) -> Result<Value, String> {
    let mut map = agent::field_map(kind, draft)?;
    // PR 9's forms: what the draft keeps where the field map cuts it.
    rows_as_needed::values(kind, draft, &mut map);
    // A row family's row the upload leaves out still shows what the draft
    // holds: 1702RT writes its "(Add more...)" rows only once two or more
    // are saved, but a single row is already the filer's entry.
    let def = kind.definition();
    for entry in def.boxes.iter().filter(|entry| entry.family.is_some()) {
        if map.contains_key(&entry.key) || catalogs::inactive_schedule(kind, &entry.key, draft) {
            continue;
        }
        let path = match def.bindings.get(&entry.key).map(|bound| &bound.binding) {
            Some(
                Binding::Text { path, .. }
                | Binding::Amount { path, .. }
                | Binding::Whole { path, .. },
            ) => path,
            _ => continue,
        };
        let shown = match draft.pointer(path) {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Number(number)) => number.to_string(),
            _ => continue,
        };
        map.insert(entry.key.clone(), shown);
    }
    // A profile box the field map leaves empty (2200S's Schedule 1 name
    // header, written only once that sheet prints) shows the draft field it
    // writes, so a locked box never reads blank; the map, XML and print are
    // unchanged.
    for entry in def
        .boxes
        .iter()
        .filter(|entry| agent::is_profile_box(def, entry))
    {
        if map
            .get(&entry.key)
            .is_some_and(|shown| !shown.trim().is_empty())
        {
            continue;
        }
        if let Some(Binding::Text { path, .. }) = def.bindings.get(&entry.key).map(|b| &b.binding)
            && let Some(Value::String(text)) = draft.pointer(path)
            && !text.trim().is_empty()
        {
            map.insert(entry.key.clone(), text.trim().to_string());
        }
    }
    // A box the official runtime stores escape()d (1601EQ's line of
    // business: `Wholesale%20trading`) shows the text the filer typed; the
    // field map, the XML and the print keep the escaped value.
    for (key, bound) in &def.bindings {
        let Binding::Text {
            path,
            date: None,
            part: None,
            ..
        } = &bound.binding
        else {
            continue;
        };
        let Some(Value::String(text)) = draft.pointer(path) else {
            continue;
        };
        let text = text.trim();
        let escaped = bir_core::official_xml::js_escape(text);
        if escaped != text && map.get(key) == Some(&escaped) {
            map.insert(key.clone(), text.to_string());
        }
    }
    // What the page shows where the field map's value is not what the box
    // holds (PR 8: 1702EX's whole name and address, an untyped count).
    rows_annual_corporate::shown(kind, draft, &mut map);
    // 1702RT Item 5: the official select keeps IC010 even while "Other" is
    // not selected (the upload keeps that raw default); the page shows the
    // election, as the print does.
    if kind == AgentFormKind::Queueable(QueueableKind::Form1702RT)
        && let Ok(atc) = serde_json::from_value::<
            bir_core::forms::form_1702rt::Form1702RTAtcSelection,
        >(draft["atc"].clone())
    {
        map.insert(
            "frm1702RT:drpPg1I5AtcOther".into(),
            atc.elected_other_code(),
        );
    }
    // PR 10's forms: what the draft keeps where the field map shows it
    // otherwise (display only).
    rows_donor_estate::values(kind, draft, &mut map);
    for (key, official) in occurrence_keys(kind) {
        if !map.contains_key(key)
            && let Some(value) = map.get(official).cloned()
        {
            map.insert(key.clone(), value);
        }
    }
    // 1701Q's Civil Status, a page box with no official key (PR 5).
    rows_income_q::values(kind, draft, &mut map);
    // 1700, 1701, 1701A and 1701MS: the spouse's TIN boxes and 1700's
    // display fixes (PR 7, rows_annual_individual.rs).
    rows_annual_individual::values(kind, draft, &mut map);
    Ok(Value::Object(
        map.into_iter()
            .map(|(key, value)| (key, Value::String(value)))
            .collect(),
    ))
}

/// Whether `draft` is still a Draft. A notice that asks the filer to check
/// something before filing (D5's 1604E rows, PR 8's 1702RT Schedule IV)
/// shows only then: on a return that left Draft it could never clear.
fn is_draft_return(kind: AgentFormKind, draft: &Value) -> bool {
    agent::identity(kind, draft).is_ok_and(|identity| identity.status == FilingStatus::Draft)
}

fn status_name(status: &FilingStatus) -> String {
    format!("{status:?}")
}

/// Stack for form evaluation. The async halves run on the executor's worker
/// threads (512 KB on macOS); a form's validators compile regexes on first
/// use, and in debug builds that alone overflowed the worker stack (2551Q's
/// phone check took the app down with SIGILL).
const EVALUATE_STACK: usize = 16 * 1024 * 1024;

/// Run `work` on a thread of its own with [`EVALUATE_STACK`]. The async
/// halves call it for everything that reads the typed draft: deserializing a
/// large form (1702MX) in a debug build overflows a 512 KB worker stack too,
/// and GPUI Fast runs host futures on those workers.
fn on_large_stack<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    // The worker runs on this thread's penalty clock (a pinned one in
    // tests), so its compute sees the same today.
    let clock = bir_core::forms::penalty_items::capture_clock();
    std::thread::Builder::new()
        .name("screen-form-evaluate".into())
        .stack_size(EVALUATE_STACK)
        .spawn(move || clock.run(work))
        .map_err(|error| error.to_string())?
        .join()
        .map_err(|_| "validation stopped unexpectedly".to_string())
}

/// Recompute and validate an editable draft in place; a filed return is
/// validated on a copy so it keeps the values it was filed with. `checked`:
/// the 1604E rows whose D5 notice the filer marked checked
/// (`rows_1604::checked_rows`, read on the host thread beforehand).
fn evaluate_here(
    kind: AgentFormKind,
    draft: &mut Value,
    checked: &BTreeSet<String>,
) -> Result<(Value, Value, FilingStatus), String> {
    let status = agent::identity(kind, draft)?.status;
    let mut errors = if status == FilingStatus::Draft {
        agent::validate(kind, draft)?
    } else {
        agent::validate(kind, &mut draft.clone())?
    };
    // A message naming another item number than the printed one reads the
    // printed number (D6; PR 8's forms).
    rows_annual_corporate::printed_item_numbers(kind, &mut errors);
    // The same for 1604F and 1604C (D6, rows_1604.rs).
    rows_1604::printed_item_numbers(kind, &mut errors);
    let mut errors = errors_json(kind, &errors);
    // A page notice beside the form's own messages (PR 4: a stored 2553 row
    // whose entry is not the one the sheet prints there).
    if let Value::Array(list) = &mut errors {
        list.extend(rows_dst_pt_vat::notices(kind, draft));
        list.extend(rows_2550m::notices(kind, draft));
        list.extend(rows_annual_corporate::notices(kind, draft));
        list.extend(rows_annual_individual::notices(kind, draft));
        // PR 9's notices: a stored partial date the page shows blank.
        list.extend(rows_as_needed::notices(kind, draft));
        list.extend(rows_1604::notices(kind, draft, checked));
        list.extend(undated_sale_notice(kind, draft));
    }
    Ok((values_json(kind, draft)?, errors, status))
}

/// What an undated 1606 Draft says (decision P4-3: 1606 is as needed,
/// dated by its sale). A 1606 Draft saved before P4-3 holds no
/// `trigger_date_entered`, so it is off Home and the Calendar until the
/// filer enters its sale date; its stored bytes are left as they are.
const UNDATED_SALE_NOTICE: &str = "Enter the sale date to put this return on the calendar.";

/// What an undated pre-filled Draft's penalty boxes say (it computes none:
/// `PenaltyItems::awaits_trigger_date`): "Enter the sale date to compute
/// penalties." on 1606, the form's own trigger on the others. `None` once
/// it is dated or has left Draft.
fn undated_penalty_note(
    kind: AgentFormKind,
    draft: &Value,
    status: &FilingStatus,
) -> Option<String> {
    let code = kind.form_code();
    if !bir_core::forms::event_trigger::PREFILLED_TRIGGER_FORMS.contains(&code)
        || *status != FilingStatus::Draft
        || draft["trigger_date_model"] != true
        || draft["trigger_date_entered"] == true
    {
        return None;
    }
    // The rule for this return's own kind (2552: a primary offering runs from
    // listing, otherwise from collection), shared with the Calendar.
    let trigger = bir_core::forms::event_trigger::due_rule_for(code, draft)
        .or_else(|| bir_core::calendar_rules::event_due_rule(code))?
        .trigger;
    Some(format!(
        "Enter the {} date to compute penalties.",
        trigger.to_lowercase()
    ))
}

fn undated_sale_notice(kind: AgentFormKind, draft: &Value) -> Vec<Value> {
    if kind.form_code() != "1606" || draft["status"] != "Draft" {
        return Vec::new();
    }
    let dated = serde_json::to_string(draft)
        .ok()
        .and_then(|json| bir_core::forms::event_trigger::event_trigger_from_json("1606", &json))
        .is_some();
    if dated {
        return Vec::new();
    }
    let keys: Vec<&String> = kind
        .definition()
        .bindings
        .keys()
        .filter(|key| !trigger_fields_of_box(kind, key).is_empty())
        .collect();
    vec![json!({
        "field": "transaction_date",
        "message": UNDATED_SALE_NOTICE,
        "keys": keys,
    })]
}

// --------------------------------------------------------- host functions

/// A lifecycle fact of a stored return, as text. The 1601C and 2551Q shapes
/// keep their lifecycle at the top level, the generic shape in `lifecycle`:
/// this is the one place that knows both.
fn lifecycle_text<'a>(draft: &'a Value, name: &str) -> Option<&'a str> {
    draft[name]
        .as_str()
        .or_else(|| draft["lifecycle"][name].as_str())
}

/// A lifecycle fact that is a yes or no (absent is no); see [`lifecycle_text`].
pub(crate) fn lifecycle_flag(draft: &Value, name: &str) -> bool {
    draft[name]
        .as_bool()
        .or_else(|| draft["lifecycle"][name].as_bool())
        .unwrap_or(false)
}

fn draft_argument(arguments: &HostArguments, index: usize) -> Result<Value, HostError> {
    let mut draft = to_json(arguments.value(index)?);
    if !draft.is_object() {
        return Err(host_error("draft must be an object"));
    }
    // Whether a send was a dry run is the worker's to say, never a page's.
    crate::bir_module::drop_client_dry_run(&mut draft);
    Ok(draft)
}

/// The dry-run fact the host read when the page opened, captured before [`draft_argument`] strips client facts.
/// This is the one deliberate exception to `draft_argument`'s rule that a dry run is never the page's to say: printing
/// trusts the page-open fact — which the host itself read from the stored row when it built the page's draft — and does
/// not look the row up again on every live-preview edit. A historical filed original keeps its own facts (no re-keying
/// by period, the fault this fixes), and a row that cannot be read again never stops its draft from printing. A page
/// can only ever weaken its own print this way; it can never make a real filing print as a test send for anyone else.
fn opened_dry_run_argument(arguments: &HostArguments, index: usize) -> Result<bool, HostError> {
    Ok(lifecycle_flag(
        &to_json(arguments.value(index)?),
        "submitted_dry_run",
    ))
}

fn print_draft_with_opened_dry_run(draft: &Value, opened_dry_run: bool) -> Value {
    let mut print_draft = draft.clone();
    if !opened_dry_run {
        return print_draft;
    }
    if print_draft["lifecycle"].is_object() {
        print_draft["lifecycle"]["submitted_dry_run"] = json!(true);
    } else {
        print_draft["submitted_dry_run"] = json!(true);
    }
    print_draft
}

/// The optional list of profile boxes the page has open (see `apply_screen_edits`).
fn unlocked_argument(arguments: &HostArguments, index: usize) -> BTreeSet<String> {
    match arguments.get(index).map(to_json) {
        Some(Value::Array(keys)) => keys
            .iter()
            .filter_map(|key| key.as_str().map(str::to_string))
            .collect(),
        _ => BTreeSet::new(),
    }
}

fn screen_form_open(
    arguments: &HostArguments,
) -> Result<impl Future<Output = HostResult> + Send + use<>, HostError> {
    open_screen_form(arguments, false)
}

/// A Form library opening: the form as a blank sample for the taxpayer. It
/// never reads or replaces a stored return, shows its period and date boxes
/// blank (`blank`) until the filer types one, and is built for next year so
/// no deadline has passed and no penalty is computed. Its draft carries
/// [`SAMPLE_MARK`]: save makes it a return once its period is set
/// ([`save_sample`]); queue and print refuse it until then.
fn screen_form_sample(
    arguments: &HostArguments,
) -> Result<impl Future<Output = HostResult> + Send + use<>, HostError> {
    open_screen_form(arguments, true)
}

/// Marks a Form library sample's draft, with the boxes it holds blank while
/// its period is not set (`{"blank": [...], "set": false}`; `blank` empty
/// and `set` true once the sample is rebuilt for a complete period). The
/// typed draft has no such field, so the host takes it off before any agent
/// call and puts it back on what it returns (`take_sample_mark`,
/// `put_sample_mark`). A sample's period parts are page inputs, never draft
/// writes: no fill lifts a period lock.
const SAMPLE_MARK: &str = "screen_form_sample";

struct SampleMark {
    blank: Vec<String>,
    /// Rebuilt for a complete period: Save makes it that period's return.
    set: bool,
}

/// The sample's mark, or `None` for a return.
fn take_sample_mark(draft: &mut Value) -> Option<SampleMark> {
    let Value::Object(object) = draft else {
        return None;
    };
    match object.remove(SAMPLE_MARK)? {
        Value::Null | Value::Bool(false) => None,
        mark => Some(SampleMark {
            blank: mark["blank"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|key| key.as_str().map(str::to_string))
                .collect(),
            set: mark["set"] == true,
        }),
    }
}

fn put_sample_mark(draft: &mut Value, mark: Option<&SampleMark>) {
    if let (Some(mark), Value::Object(object)) = (mark, draft) {
        object.insert(
            SAMPLE_MARK.into(),
            json!({ "blank": mark.blank, "set": mark.set }),
        );
    }
}

// The gate keys whose clearing notes a page fill applied inline, kept on
// the host by draft id rather than in the draft. Validation rewrites the
// draft through its typed model, so a report inside the draft can be lost
// before the autosave. Host calls for one page run on its engine's thread;
// keeping the map thread-local also keeps independent editing sessions and
// test databases apart. A fresh open replaces the page's editing session
// and clears any report its closed predecessor never saved.
#[derive(Default)]
struct InlineClearanceReport {
    generation: u64,
    // Each gate remembers which report generations showed it. A window preview
    // reports the same gate again; forgetting one generation must not erase
    // another report of the same clearing.
    gates: BTreeMap<String, BTreeSet<u64>>,
}

thread_local! {
    static INLINE_CLEARANCE_REPORTS: RefCell<BTreeMap<i64, InlineClearanceReport>> =
        const { RefCell::new(BTreeMap::new()) };
}

pub(crate) fn remember_inline_clearances(id: Option<i64>, gates: &BTreeSet<String>) -> Option<u64> {
    if gates.is_empty() {
        return None;
    }
    let id = id?;
    INLINE_CLEARANCE_REPORTS.with(|reports| {
        let mut reports = reports.borrow_mut();
        let report = reports.entry(id).or_default();
        report.generation += 1;
        let generation = report.generation;
        for gate in gates {
            report
                .gates
                .entry(gate.clone())
                .or_default()
                .insert(generation);
        }
        Some(generation)
    })
}

pub(crate) fn reported_inline_clearances(id: Option<i64>) -> BTreeSet<String> {
    let Some(id) = id else {
        return BTreeSet::new();
    };
    INLINE_CLEARANCE_REPORTS
        .with(|reports| {
            reports
                .borrow()
                .get(&id)
                .map(|report| report.gates.keys().cloned().collect())
        })
        .unwrap_or_default()
}

fn clear_inline_clearances(draft_id: i64) {
    INLINE_CLEARANCE_REPORTS.with(|reports| reports.borrow_mut().remove(&draft_id));
}

/// The saved row a clearance report belongs to: the draft itself, or the
/// filed original an unsaved amendment was copied from (the page keeps the
/// amendment's mark outside the typed draft while it edits).
pub(crate) fn clearance_report_id(draft: &Value) -> Option<i64> {
    draft["id"].as_i64().or_else(|| {
        draft
            .get(AMENDMENT_MARK)
            .and_then(|mark| mark["id"].as_i64())
    })
}

pub(crate) fn forget_inline_clearances(id: Option<i64>, generation: u64, gates: &BTreeSet<String>) {
    let Some(id) = id else {
        return;
    };
    INLINE_CLEARANCE_REPORTS.with(|reports| {
        let mut reports = reports.borrow_mut();
        let Some(reported) = reports.get_mut(&id) else {
            return;
        };
        for gate in gates {
            if let Some(shown) = reported.gates.get_mut(gate) {
                shown.remove(&generation);
                if shown.is_empty() {
                    reported.gates.remove(gate);
                }
            }
        }
        if reported.gates.is_empty() {
            reports.remove(&id);
        }
    });
}

/// The pending-notice gates whose clearing `before -> after` shows inline.
/// This is the same host-side report a page fill makes; the assistant uses
/// it when a shown window is already asking the filer to approve that same
/// clearing, so the later save does not say it again.
pub(crate) fn inline_clearances_between(
    kind: AgentFormKind,
    before: &Value,
    after: &Value,
) -> BTreeSet<String> {
    let mut gates = BTreeSet::new();
    if kind == AgentFormKind::Form2551Q {
        let was = before["tax_paid_previous"].as_f64().unwrap_or(0.0);
        let now = after["tax_paid_previous"].as_f64().unwrap_or(0.0);
        if was.abs() >= 0.005
            && now.abs() < 0.005
            && bir_core::forms::agent::draft_locks::item16_2551q::cleared_note(after).is_some()
        {
            gates.insert("2551q_item16".to_string());
        }
    }
    if kind.form_code() == "1606" {
        let cleared = bir_core::forms::agent::draft_locks::installment_1606::AMOUNT_FIELDS
            .iter()
            .any(|field| {
                before[field].as_f64().unwrap_or(0.0).abs() >= 0.005
                    && after[field].as_f64().unwrap_or(0.0).abs() < 0.005
            });
        if cleared
            && bir_core::forms::agent::draft_locks::installment_1606::lock_reason(after).is_some()
        {
            gates.insert("1606_installment".to_string());
        }
    }
    if let Some(spec) = bir_core::forms::agent::draft_locks::previous_payment::spec(kind) {
        let was = before[spec.path].as_f64().unwrap_or(0.0);
        let now = after[spec.path].as_f64().unwrap_or(0.0);
        if was.abs() >= 0.005
            && now.abs() < 0.005
            && bir_core::forms::agent::draft_locks::previous_payment::lock_reason(spec, after)
                .is_some()
        {
            gates.insert(bir_core::forms::agent::draft_locks::previous_payment::gate_key(spec));
        }
    }
    if kind.form_code() == "1601FQ" {
        use bir_core::forms::agent::draft_locks::schedule1_1601fq as gate;
        let clearances = gate::row_clearances(kind, before, after);
        if let Some((event_gate, _)) = gate::clearance_event(&clearances) {
            gates.insert(event_gate);
        }
    }
    for clearance in bir_core::forms::agent::gated_rows::clearances(kind, before, after) {
        gates.insert(clearance.gate);
    }
    gates
}

/// Queue and print take a return, never a Form library sample: the page
/// saves a sample first (`screen_form_save`), which makes it a return.
fn refuse_sample(draft: &mut Value, doing: &str) -> Result<(), HostError> {
    if take_sample_mark(draft).is_some() {
        return Err(host_error(format!(
            "a sample from the Form library cannot be {doing}; save it first, which makes it a return"
        )));
    }
    Ok(())
}

fn open_screen_form(
    arguments: &HostArguments,
    sample: bool,
) -> Result<impl Future<Output = HostResult> + Send + use<>, HostError> {
    use chrono::Datelike;
    let tin: String = arguments
        .string(0)?
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let kind = kind_of(arguments.string(1)?)?;
    let code = kind.form_code();
    let (year, period) = if sample {
        // A placeholder period: the sample is rebuilt for the one its filer
        // completes, and holds every period-derived box until then.
        let next = u16::try_from(chrono::Local::now().year() + 1)
            .map_err(|_| host_error("year is out of range"))?;
        (next, page_period(code, 1).map_err(host_error)?)
    } else {
        let year =
            u16::try_from(arguments.integer(2)?).map_err(|_| host_error("year is out of range"))?;
        (
            year,
            page_period(code, arguments.integer(3)?).map_err(host_error)?,
        )
    };
    // The exact stored return to open (an offer's `opens.key`): a
    // transaction's `MMDD`, 2553's quarter; gone, the open fails. Or the key
    // a new return is started under (`opens.new_key`: the typed date of a
    // sample with no stored return).
    let (exact, new_key, new_key_from) = if sample {
        (None, None, None)
    } else {
        (
            arguments.get(4).and_then(|key| to_json(key).as_i64()),
            arguments.get(5).and_then(|key| to_json(key).as_i64()),
            arguments
                .get(6)
                .and_then(|from| to_json(from).as_str().map(str::to_string)),
        )
    };
    // The draft to show; the one the profile alone makes for this period
    // (what decides whether the profile filled a box); and for a sample, one
    // for another year and period (what tells which boxes follow the period).
    let (draft, from_profile, build, filed_original, (followed, carried), notes, checked, consumed) =
        with_database(|db| {
            let profile = db
                .get_profile_for_year(&tin, year)
                .map_err(|error| host_error(error.to_string()))?
                .ok_or_else(|| host_error(format!("no taxpayer profile with TIN {tin}")))?;
            let mut draft =
                load_draft(db, kind, &profile, year, period, sample, exact).map_err(host_error)?;
            if let Some(id) = draft["id"].as_i64() {
                clear_inline_clearances(id);
            }
            // The stored bytes decide whether opening must migrate a dormant
            // gated value. Compute a copy rather than trusting the loaded
            // draft: profile refresh or model migration may already have
            // changed the in-memory copy before this check.
            let stored_on_open = if sample {
                None
            } else {
                match draft["id"]
                    .as_i64()
                    .map(|id| db.draft_summary_and_json(id))
                    .transpose()
                {
                    Ok(stored) => stored
                        .flatten()
                        .and_then(|(_, data_json)| serde_json::from_str::<Value>(&data_json).ok()),
                    Err(error) => {
                        tracing::warn!(
                            "{code}: reading the stored draft for gate migration failed: {error}"
                        );
                        None
                    }
                }
            };
            let clearance_on_open = stored_on_open.as_ref().is_some_and(|stored| {
                let mut computed = stored.clone();
                if agent::compute(kind, &mut computed).is_err() {
                    return false;
                }
                let mut clearances =
                    bir_core::forms::agent::draft_locks::pending_notices::clearance(
                        kind, stored, &computed,
                    );
                // 0619E/F's official load keeps that dormant amount; it is
                // not an open-time clearing and must not create a migration
                // save or a notice.
                if matches!(kind.form_code(), "0619E" | "0619F")
                    && let Some(spec) =
                        bir_core::forms::agent::draft_locks::previous_payment::spec(kind)
                {
                    let gate =
                        bir_core::forms::agent::draft_locks::previous_payment::gate_key(spec);
                    clearances.retain(|(clearance, _)| clearance != &gate);
                }
                !clearances.is_empty()
            });
            // The migration is a normal guarded draft save before any profile
            // follow can hide the transition: recompute clears the dormant
            // value and `save_draft` records its pending notice atomically.
            // A failed save never stops the return opening.
            if clearance_on_open {
                let mut migration = draft.clone();
                match save_open_gate_migration(db, kind, &mut migration) {
                    Ok(_) => draft = migration,
                    Err(error) => {
                        tracing::warn!("{code}: clearing a dormant gated value failed: {error}")
                    }
                }
            }
            // Compatibility for 2551Q once-notes while any pre-pending row is
            // still nonzero; the pending notice is the normal path.
            let item16_precleared_on_open = kind == AgentFormKind::Form2551Q
                && stored_on_open.as_ref().is_some_and(|stored| {
                    stored["tax_paid_previous"].as_f64().unwrap_or(0.0).abs() >= 0.005
                        && bir_core::forms::agent::draft_locks::item16_2551q::cleared_note(stored)
                            .is_some()
                });
            let mut from_profile = if sample {
                draft.clone()
            } else {
                load_draft(db, kind, &profile, year, period, true, None).map_err(host_error)?
            };
            // A stored return the page opens brings the parts it had typed (a
            // date typed over two sessions, a part edited after a restart).
            if !sample && !draft["id"].is_null() {
                seed_typed_parts(kind, &draft);
            }
            // A new draft built here follows the typed-trigger model.
            mark_typed_trigger_model(kind, &mut draft);
            let mut consumed = None;
            // A new return started for the date its key names.
            if let Some(key) = new_key
                && exact.is_none()
                && draft["id"].is_null()
            {
                let parts = sample_period_parts(kind);
                let typed = typed_from_key(year, key);
                // On a form with a trigger date, a key that names a day (`MMDD`)
                // is written, and dates the return, only when this host offered
                // it for the sample this open names (`screen_form_sample_period`;
                // the page passes the sample's `created_at` as `new_key_from`);
                // the offer is consumed once the open has succeeded. A key the
                // client sends alone writes no date at all (D8c). Other forms
                // take the key as before.
                let has_trigger = !bir_core::forms::event_trigger::trigger_paths(code).is_empty();
                let offer = new_key_from
                    .as_ref()
                    .filter(|_| has_trigger && typed.day.is_some())
                    .map(|from| ((code.to_string(), tin.clone(), from.clone()), year, key))
                    .filter(|offer| issued_offers().contains(offer));
                let issued = offer.is_some();
                consumed = offer;
                if !has_trigger || typed.day.is_none() || issued {
                    write_typed_period(kind, &parts, &typed, &mut draft).map_err(host_error)?;
                    write_typed_period(kind, &parts, &typed, &mut from_profile)
                        .map_err(host_error)?;
                }
                if issued {
                    for (part_key, _) in &parts {
                        mark_trigger_date(kind, &mut draft, part_key);
                    }
                }
            }
            // A brand-new return starts with the answers of the previous
            // period's return, or the template's (owner's decision 9),
            // before it follows the profile, so profile boxes still win.
            if !sample && draft["id"].is_null() {
                carry_forward::carry_into(db, kind, &tin, year, period, &mut draft);
            }
            // A stored Draft follows the tax profile in every box the filer did
            // not edit on it, saved quietly; the page says what changed.
            // Never in the way of opening it: a follow or save that fails leaves
            // the draft open as it is (or as followed, in memory).
            let followed = if sample {
                None
            } else {
                follow_profile(kind, &mut draft, &from_profile).unwrap_or_else(|error| {
                    tracing::warn!("{code}: following the tax profile failed: {error}");
                    None
                })
            };
            let stored = match followed.as_ref().map(|_| stored_return(db, kind, &draft)) {
                Some(Ok(stored)) => stored.is_some(),
                Some(Err(error)) => {
                    tracing::warn!("{code}: reading the stored return to save it failed: {error}");
                    false
                }
                None => false,
            };
            if stored {
                let mut saved = draft.clone();
                match refuse_replacing_a_stored_return(db, kind, &saved)
                    .and_then(|()| settle_trigger_flag(db, kind, &mut saved))
                    .and_then(|()| agent::save_draft(kind, db, &mut saved))
                {
                    Ok(_) => draft = saved,
                    Err(error) => {
                        tracing::warn!("{code}: saving the followed draft failed: {error}")
                    }
                }
            }
            let followed = followed.unwrap_or_default();
            let build = if sample {
                let period = page_period(code, 2).map_err(host_error)?;
                Some(SampleBuild {
                    other: Some(
                        load_draft(db, kind, &profile, year + 1, period, true, None)
                            .map_err(host_error)?,
                    ),
                })
            } else {
                None
            };
            let filed_original = if sample {
                Value::Null
            } else {
                filed_original(db, kind, &draft).map_err(host_error)?
            };
            // A note a stored return shows once (D3: a filed third-quarter
            // 1701Q charged under October 15), offered until the page records it
            // seen (`screen_form_notes_seen`).
            let notes = if sample {
                Vec::new()
            } else {
                rows_income_q::once_notes(db, kind, &draft, item16_precleared_on_open)
            };
            // The 1604E rows the filer marked checked (D5).
            let checked = rows_1604::checked_rows(db, kind, &draft);
            let carried = carry_forward::open_fields(db, kind, &tin, &draft);
            Ok((
                draft,
                from_profile,
                build,
                filed_original,
                (followed, carried),
                notes,
                checked,
                consumed,
            ))
        })?;
    // The tax facts this return reads that are not set (decision 3), and
    // the "Save to profile?" answers already remembered for its taxpayer
    // and year (Q1·a): read apart from the open above, and never in the
    // way of opening.
    let (facts, profile_asked, profile_ask_unknown) = if sample {
        (None, Vec::new(), false)
    } else {
        with_database(|db| {
            let (asked, unknown) = match fact_asks::profile_asked(db, kind, &draft) {
                Ok(asked) => (asked, false),
                Err(error) => {
                    tracing::warn!(
                        "{}: reading the remembered profile asks failed: {error}",
                        kind.form_code()
                    );
                    (Vec::new(), true)
                }
            };
            Ok((fact_asks::context_of(db, kind, &draft), asked, unknown))
        })
        .unwrap_or_else(|error| {
            tracing::warn!(
                "{}: reading the tax facts and profile asks failed: {}",
                kind.form_code(),
                error.message()
            );
            (None, Vec::new(), true)
        })
    };
    // What the page says about the stored return's send (send_state.rs),
    // read apart and never in the way of opening.
    let send = match draft["id"].as_i64() {
        Some(id) if !sample => with_database(|db| {
            crate::send_state::stored_send(db, id).map_err(|error| host_error(error.to_string()))
        })
        .unwrap_or_else(|error| {
            tracing::warn!("{code}: reading the send state failed: {}", error.message());
            Value::Null
        }),
        _ => Value::Null,
    };
    Ok(async move {
        let mut opened = on_large_stack(move || {
            opened_json(kind, year, period, draft, from_profile, build, checked)
        })
        .and_then(|result| result)
        .map_err(host_error)?;
        // The whole open has succeeded: the offer it used is spent.
        if let Some(offer) = consumed {
            issued_offers().remove(&offer);
        }
        opened["filed_original"] = filed_original;
        opened["profile_updates"] = json!(followed);
        opened["notes"] = json!(notes);
        opened["send"] = send;
        for (field, value) in carried {
            opened[field] = value;
        }
        // The cards, the blocking messages and the "Save to profile"
        // entries of a Draft (decisions 3, 5 and 8; Q1 P1b, Q1a).
        let (asks, fact_errors, profile_save) = match &facts {
            Some(facts) if opened["status"] == "Draft" => {
                let fields = fact_asks::error_fields(&opened["errors"]);
                let checks =
                    fact_asks::checks(kind, facts, &opened["draft"], &opened["values"], &fields);
                // A boxed fact's own sentence replaces the form's for the
                // same box (B5/B7): one message, not two.
                fact_asks::covered_errors(&mut opened["errors"], &checks);
                let mut profile_save =
                    fact_asks::profile_save(kind, &opened["profile_edit"], facts);
                // Each entry carries what the profile makes for its box, so
                // the page asks only when the answer differs (Q1 P1b).
                if let (Some(entries), Some(values)) = (
                    profile_save.as_object_mut(),
                    opened["profile_values"].as_object(),
                ) {
                    for (key, entry) in entries.iter_mut() {
                        if let Some(value) = values.get(key) {
                            entry["profile"] = value.clone();
                        }
                    }
                }
                (
                    fact_asks::asks(kind, facts),
                    fact_asks::block_errors(&checks),
                    profile_save,
                )
            }
            _ => (json!([]), json!([]), json!({})),
        };
        if let Some(opened) = opened.as_object_mut() {
            opened.remove("profile_values");
        }
        opened["asks"] = asks;
        opened["fact_errors"] = fact_errors;
        opened["profile_save"] = profile_save;
        opened["profile_asked"] = match &facts {
            Some(_) if opened["status"] == "Draft" => json!(profile_asked),
            _ => json!([]),
        };
        if profile_ask_unknown {
            opened["profile_ask_unknown"] = json!(true);
        }
        if let Some(facts) = &facts
            && opened["status"] == "Draft"
        {
            opened["guessed"] = json!(fact_asks::guessed_keys(kind, facts, &opened["draft"]));
        }
        Ok(json(opened))
    })
}

/// How a sample is built: `other`, a draft for another year and period
/// while the filer has not set one (`None` once the sample is rebuilt for a
/// complete period).
struct SampleBuild {
    other: Option<Value>,
}

/// Under a locked box the page shows blank (`lock_notes`), why it is shut,
/// in the filer's words: never a key name or the app's internal reason.
const NOTE_COMPUTED: &str = "Computed by the form.";
const NOTE_PROFILE: &str = "Comes from the tax profile.";
const NOTE_IDENTITY: &str = "Set by the return you opened (its taxpayer and period).";
const NOTE_REPEAT: &str = "Repeats another box on this form; fill it there.";
const NOTE_NOT_YET: &str = "Can't be filled on this page yet.";
/// 2553's classification column: the row's ATC decides it.
const NOTE_FOLLOWS_ATC: &str = "Follows the ATC chosen in this row.";
/// A box the official page keeps shut from load (PR 7: 1701 Part VIII
/// column B, probe.rs `SHUT_ON_OFFICIAL_PAGE`).
const NOTE_SHUT: &str = "The official form keeps this box shut; it files as 0.00.";
/// 1701Q's (PR 5), 1701's (PR 7), the excise returns' (PR 11) and 1800's and
/// 1801's (P4-4) penalties kept as the filer entered them.
const NOTE_KEPT: &str = "Kept as entered before penalties were computed.";
/// Only for a box a form group is assigned to open (the pinned list).
const NOTE_ASSIGNED: &str = "Can't be filled on this page yet. It will be added for this form.";

/// Shut boxes each assigned to the form group that opens them
/// (`CODE key…: reason | group`), the same list the locked-and-blank
/// invariant pins.
const ASSIGNED_SHUT_BOXES: &str = include_str!("screen_form_module/locked_and_blank.txt");

/// Whether a form group is assigned to open `code`'s box `key`.
fn assigned_to_open(code: &str, key: &str) -> bool {
    ASSIGNED_SHUT_BOXES
        .lines()
        .filter(|line| !line.starts_with('#') && line.contains(" | "))
        .any(|line| {
            let mut words = line.split(' ');
            words.next() == Some(code)
                && words.next().map(|word| word.trim_end_matches(':')) == Some(key)
        })
}

/// A lock's reason as a filer reads it (see the NOTE_* texts), for
/// `code`'s box `key`.
fn lock_note_for(code: &str, key: &str, reason: &str) -> &'static str {
    if rows_withholding::preprinted(code, key) {
        return rows_withholding::PREPRINTED;
    }
    // 1601FQ's Schedule 1 gate explains why even its computed column is shut.
    if reason == bir_core::forms::agent::draft_locks::schedule1_1601fq::LOCK {
        return bir_core::forms::agent::draft_locks::schedule1_1601fq::LOCK;
    }
    // A column or box the schema marks computed (the overrides carry each
    // marking's evidence) never "can't be filled yet": it is the form's own.
    if schema_computed(code, key) {
        return NOTE_COMPUTED;
    }
    if let Some(note) = rows_annual_corporate::live_lock_note(reason) {
        return note;
    }
    if let Some(note) = bir_core::forms::agent::gated_rows::lock_note(code, key, reason) {
        return note;
    }
    match lock_note(reason) {
        NOTE_NOT_YET if assigned_to_open(code, key) => NOTE_ASSIGNED,
        note => note,
    }
}

/// Each module's "kept as entered" lock reason and the note it shows, one
/// entry per module constant: `lock_note` looks a reason up
/// here by the constant itself, so a module rewording its constant keeps
/// its note. A test fails when a module declares a `KEPT_AS_ENTERED` the
/// table lacks.
const KEPT_NOTES: [(&str, &str, &str); 3] = [
    ("rows_income_q", rows_income_q::KEPT_AS_ENTERED, NOTE_KEPT),
    (
        "rows_annual_individual",
        rows_annual_individual::KEPT_AS_ENTERED,
        NOTE_KEPT,
    ),
    ("rows_excise", rows_excise::KEPT_AS_ENTERED, NOTE_KEPT),
];

/// A lock's reason as a filer reads it (see the NOTE_* texts).
fn lock_note(reason: &str) -> &'static str {
    use bir_core::forms::agent::Lock;
    if let Some((_, _, note)) = KEPT_NOTES.iter().find(|(_, kept, _)| *kept == reason) {
        return note;
    }
    // 1606's installment gate's lock is short; its note says what the filer
    // is to do.
    if reason == bir_core::forms::agent::draft_locks::installment_1606::LOCK {
        return bir_core::forms::agent::draft_locks::installment_1606::LOCK_NOTE;
    }
    // 1601FQ's Schedule 1 gate uses the official page's words as its lock.
    if reason == bir_core::forms::agent::draft_locks::schedule1_1601fq::LOCK {
        return bir_core::forms::agent::draft_locks::schedule1_1601fq::LOCK;
    }
    // 2551Q's 8% penalty reasons are already the filer's words.
    if reason == penalties::KEPT_ON_EIGHT_PERCENT {
        return penalties::KEPT_ON_EIGHT_PERCENT;
    }
    if reason == penalties::EIGHT_PERCENT {
        return penalties::EIGHT_PERCENT;
    }
    // 2551Q Item 16's gate reasons are already the filer's words.
    if reason == bir_core::forms::agent::draft_locks::item16_2551q::AMENDED_LOCK {
        return bir_core::forms::agent::draft_locks::item16_2551q::AMENDED_LOCK;
    }
    if reason == bir_core::forms::agent::draft_locks::item16_2551q::EIGHT_PERCENT_LOCK {
        return bir_core::forms::agent::draft_locks::item16_2551q::EIGHT_PERCENT_LOCK;
    }
    if let Some(spec) = bir_core::forms::agent::draft_locks::previous_payment::SPECS
        .iter()
        .find(|spec| spec.lock == reason)
    {
        return spec.lock;
    }
    if reason.starts_with("computed") {
        NOTE_COMPUTED
    } else if reason == Lock::Profile.reason() || reason.contains("from the tax profile") {
        NOTE_PROFILE
    } else if reason == Lock::Identity.reason() {
        NOTE_IDENTITY
    } else if reason.starts_with("repeats `") && reason.ends_with("; fill it there") {
        NOTE_REPEAT
    } else if reason.ends_with(bir_core::forms::agent::probe::SHUT_REASON) {
        NOTE_SHUT
    } else if reason == bir_core::forms::agent::draft_locks::dst_pt_vat::PRINTED_LOCK {
        // 2553 rows 14-17: the July 1999 sheet preprints the row's
        // classification, ATC and rate; only the amounts are typed.
        rows_withholding::PREPRINTED
    } else if reason == bir_core::forms::agent::draft_locks::dst_pt_vat::CLASSIFICATION_LOCK {
        NOTE_FOLLOWS_ATC
    } else {
        // Unmapped, derived, written by the app, or a field this page
        // cannot write: shut until the form's own work opens it.
        NOTE_NOT_YET
    }
}

/// Boxes whose lock note the page draws whatever the box shows; it draws
/// every other lock note only while its box is blank. A kept penalty
/// group's boxes say "Kept as entered before penalties were computed." over
/// 0.00 too (maintainer decision (kept note over held amounts)), and 1702RT
/// item 42, which always shows an
/// amount, says why it is shut (maintainer decision (pre-2020 MCIT is 2% of gross)).
fn notes_always(kind: AgentFormKind, draft: &Value) -> Vec<String> {
    // A kept group off the return as it stands is locked as not on the
    // return, not as kept: its note keeps the blank-only rule.
    let mut keys: Vec<String> = penalties::computed_groups(kind)
        .into_iter()
        .filter(|group| {
            penalties::kept(kind, group, draft) && penalties::applies(kind, group, draft)
        })
        .flat_map(|group| group.keys)
        .collect();
    keys.extend(rows_annual_corporate::notes_always(kind, draft));
    // 2551Q Item 16 is zero even while shut, so the blank-only note rule
    // would never say why. Its gate's sentence is drawn whenever it is shut.
    if kind == AgentFormKind::Form2551Q
        && bir_core::forms::agent::draft_locks::item16_2551q::lock_reason(draft).is_some()
    {
        keys.push(bir_core::forms::agent::draft_locks::item16_2551q::KEY.to_string());
    }
    if let Some(spec) = bir_core::forms::agent::draft_locks::previous_payment::spec(kind)
        && bir_core::forms::agent::draft_locks::previous_payment::lock_reason(spec, draft).is_some()
    {
        keys.push(spec.key.to_string());
    }
    keys
}

/// What `screen_form_open`, `screen_form_sample` and a rebuilt sample answer.
fn opened_json(
    kind: AgentFormKind,
    year: u16,
    period: u8,
    mut draft: Value,
    from_profile: Value,
    sample: Option<SampleBuild>,
    checked: BTreeSet<String>,
) -> Result<Value, String> {
    let code = kind.form_code();
    // What a stored 1702RT draft held in items 40, 41, 42 and 57 before
    // opening recomputed them (maintainer decisions (pre-2020 MCIT is 2% of
    // gross; pre-2020 1702RT computed like BIR); `finish` marks
    // it), for the notices below.
    let stored_pre_2020 = rows_annual_corporate::take_pre_2020_held(&mut draft);
    let (mut values, mut errors, status) = evaluate_here(kind, &mut draft, &checked)?;
    if let Value::Array(list) = &mut errors {
        list.extend(rows_annual_corporate::rt_pre_2020_notices(
            stored_pre_2020,
            &draft,
        ));
    }
    // Test failure injection: the page build fails after the draft is
    // evaluated — the open keeps the offer it was issued.
    #[cfg(test)]
    if tests::render_fails(&draft) {
        return Err("the page JSON could not be built".to_string());
    }
    let mut from_profile_draft = from_profile;
    agent::compute(kind, &mut from_profile_draft)?;
    let from_profile = agent::FromProfile {
        values: values_json(kind, &from_profile_draft)?,
        draft: from_profile_draft,
    };
    // A Draft with no baseline: what differs from the profile now, never
    // changed here (the page offers "Use profile values").
    let differs = profile_differs(kind, &mut draft, &from_profile.draft).unwrap_or_else(|error| {
        tracing::warn!("{code}: comparing with the tax profile failed: {error}");
        Vec::new()
    });
    // The base map, then the draft-dependent layer over it (PR 4's 2000 and
    // 2553 boxes, PR 8's annual corporate boxes, PR 9's 2552 cells, each
    // computed penalty group not edited, and 1701Q's spouse penalties taken
    // off again): both bir-core's, the one computation `agent::fill` refuses.
    let mut locks = agent::locks(kind, &from_profile);
    agent::draft_locks(kind, &draft, &mut locks);
    let profile = agent::profile_keys(kind, &from_profile);
    let profile_edit = agent::profile_edit_keys(kind, &from_profile);
    // The value the profile makes for each box "Save to profile" may ask
    // about (Q1 P1b): the profile boxes opened with Edit, and the boxes
    // that answer a fact with a writable box of its own. The page compares
    // the box's value to it to tell a new answer from the profile's own.
    let profile_values: Map<String, Value> = profile_edit
        .iter()
        .chain(fact_asks::boxed_boxes(kind).iter().map(|(key, _)| key))
        .filter_map(|key| {
            from_profile
                .values
                .get(key.as_str())
                .map(|value| (key.clone(), value.clone()))
        })
        .collect();
    let parts = if sample.is_some() {
        sample_period_parts(kind)
    } else {
        Vec::new()
    };
    let mut blank: Vec<String> = Vec::new();
    let mut needs = Map::new();
    if let Some(build) = &sample {
        if let Some(other) = &build.other {
            let mut other = other.clone();
            agent::compute(kind, &mut other)?;
            let other = values_json(kind, &other)?;
            // The period parts start blank, and so does everything that
            // follows the period until the filer sets it.
            blank = parts.iter().map(|(key, _)| key.clone()).collect();
            for key in sample_blank_keys(kind, &values, &other) {
                if !blank.contains(&key) {
                    blank.push(key);
                }
            }
        }
        // Period parts are page inputs in a sample, however a return locks
        // them; a period box the form computes stays shut.
        for (key, _) in &parts {
            locks.remove(key);
        }
        for key in DERIVED_PERIOD_BOXES {
            if schema_keys(code).contains(key) {
                locks.insert(key.to_string(), json!("computed from the year-end month"));
            }
        }
        for key in &blank {
            if locks.contains_key(key) {
                needs.insert(key.clone(), json!(SAMPLE_NEEDS));
            }
        }
    }
    // An undated pre-filled Draft computes no penalties (decision P4-3):
    // its penalty boxes say what they wait for.
    if let Some(note) = undated_penalty_note(kind, &draft, &status) {
        for group in penalties::computed_groups(kind) {
            for key in group.keys {
                needs.entry(key).or_insert_with(|| json!(note));
            }
        }
    }
    blank_sample(&blank, &mut values, &mut errors);
    // A printed box the filer cannot fill says why while it is blank (the
    // schema's reviewed `why`).
    let mut whys = Map::new();
    for (key, why) in schema_whys(code) {
        let blank = values[key.as_str()]
            .as_str()
            .is_none_or(|shown| shown.trim().is_empty());
        if blank && locks.contains_key(&key) && !needs.contains_key(&key) {
            whys.insert(key, json!(why));
        }
    }
    // 1800/1801 (PR 10): an untouched item 1 date says nothing on open,
    // and the page keeps it quiet until the date is edited or checked.
    rows_donor_estate::hold_untouched_date(kind, &draft, &mut errors);
    let quiet = rows_donor_estate::quiet(kind, &draft);
    let lock_notes: Map<String, Value> = locks
        .iter()
        .map(|(key, reason)| {
            let reason = reason.as_str().unwrap_or("");
            // 2551Q's Item 13 locked to its filed Q1 is already the filer's
            // words, with the year.
            let note = if reason.starts_with(agent::draft_locks::item_13::REASON_START) {
                reason
            } else {
                lock_note_for(code, key, reason)
            };
            (key.clone(), json!(note))
        })
        .collect();
    let stored_period = if sample.is_some() {
        None
    } else {
        stored_period(kind, &draft)
    };
    let options = catalogs::options(kind, &draft);
    let off = if status == FilingStatus::Draft {
        conditions::off_boxes(kind, &draft, &values)
    } else {
        Map::new()
    };
    let penalty_groups = penalties::json(kind, &draft);
    let noted = notes_always(kind, &draft);
    let pool_texts = combs::pool_texts(kind, &draft);
    let mark = sample.as_ref().map(|build| SampleMark {
        blank: blank.clone(),
        set: build.other.is_none(),
    });
    put_sample_mark(&mut draft, mark.as_ref());
    let period_parts: Vec<Value> = parts
        .iter()
        .map(|(key, part)| {
            let quarter = match part {
                PeriodPart::Quarter(quarter) => Some(*quarter),
                _ => None,
            };
            json!({ "key": key, "part": part.name(), "quarter": quarter })
        })
        .collect();
    // What a box waits for, from every form group's rows (each returns
    // nothing for a form it does not own).
    let mut waits = rows_withholding::waits(kind);
    waits.extend(rows_monthly::waits(kind));
    waits.extend(rows_dst_pt_vat::waits(kind));
    waits.extend(rows_annual_corporate::waits(kind));
    waits.extend(rows_annual_individual::waits(kind));
    waits.extend(rows_as_needed::waits(kind, &draft));
    Ok(json!({
        "form_code": code,
        "year": year,
        "period": period,
        "status": status_name(&status),
        "editable": status == FilingStatus::Draft,
        "profile_prerequisites": if status == FilingStatus::Draft && sample.is_none() {
            profile_prerequisites::of(kind, &draft)?
        } else { json!([]) },
        "stored_period": stored_period,
        "draft": draft,
        "values": values,
        "options": options,
        "locks": locks,
        "lock_notes": lock_notes,
        "notes_always": noted,
        "profile": profile,
        "profile_edit": profile_edit,
        "profile_values": Value::Object(profile_values),
        "sample": sample.is_some(),
        "blank": blank,
        "needs": needs,
        "whys": whys,
        "waits": waits,
        "off": off,
        "penalties": penalty_groups,
        "pools": pool_texts,
        "period_parts": period_parts,
        "period_set": sample.as_ref().is_some_and(|build| build.other.is_none()),
        "profile_differs": differs,
        // A filed return: what the tax profile changed after it (decision 5).
        "profile_changed": fact_asks::filed_changes(kind, &status, &draft, &from_profile.draft),
        "submitted_at": lifecycle_text(&draft, "submitted_at"),
        // The worker's send of this return was a dry run (nothing reached BIR).
        "submitted_dry_run": lifecycle_flag(&draft, "submitted_dry_run"),
        // ...and it went to the mock relay, as the worker recorded it then (not how this run sends).
        "submitted_via_relay": lifecycle_flag(&draft, "submitted_via_relay"),
        "confirmed_at": lifecycle_text(&draft, "confirmed_at"),
        "errors": errors,
        "quiet": quiet,
    }))
}

/// A sample's filer typed period parts (key -> value). While the period is
/// incomplete the answer is `{complete: false}`. Complete, it is either
/// `existing` (this taxpayer already has a stored return of the form for
/// that period: its period, label, status, last save and total payable),
/// or `sample`, a fresh sample built from the profile for exactly that
/// period, with nothing held and no trace of the placeholder period. Both
/// carry `opens`, the year and period `screen_form_open` takes for it.
fn screen_form_sample_period(
    arguments: &HostArguments,
) -> Result<impl Future<Output = HostResult> + Send + use<>, HostError> {
    let tin: String = arguments
        .string(0)?
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let kind = kind_of(arguments.string(1)?)?;
    let code = kind.form_code();
    let typed: Map<String, Value> = match to_json(arguments.value(2)?) {
        Value::Object(map) => map,
        _ => return Err(host_error("parts must be an object of key -> value")),
    };
    let parts = sample_period_parts(kind);
    let raw_parts = typed.clone();
    let typed = read_typed_period(code, &parts, &typed);
    enum Answer {
        Incomplete,
        Existing(Value, Value),
        Fresh(Value, u16, u8, Value),
    }
    let answer = match complete_period(kind, &parts, &typed) {
        None => Answer::Incomplete,
        Some((year, period)) => with_database(|db| {
            let profile = db
                .get_profile_for_year(&tin, year)
                .map_err(|error| host_error(error.to_string()))?
                .ok_or_else(|| host_error(format!("no taxpayer profile with TIN {tin}")))?;
            let mut draft =
                load_draft(db, kind, &profile, year, period, true, None).map_err(host_error)?;
            mark_typed_trigger_model(kind, &mut draft);
            write_typed_period(kind, &parts, &typed, &mut draft).map_err(host_error)?;
            // The filer typed this period. Only a typed day makes it the
            // trigger date (a removal's Item 1): a monthly form's period is
            // complete with month and year alone, and its day is then still
            // the constructor's (D8c), as in `open_screen_form`.
            if typed.day.is_some() {
                for (key, _) in &parts {
                    mark_trigger_date(kind, &mut draft, key);
                }
            }
            agent::compute(kind, &mut draft).map_err(host_error)?;
            // A per-transaction form numbered by entry, not by date, cannot
            // match a typed date to a stored return.
            let numbered = NUMBERED_FORMS.contains(&code);
            let stored = if numbered {
                stored_for_date(db, kind, &draft).map_err(host_error)?
            } else {
                stored_for_period(db, kind, &draft).map_err(host_error)?
            };
            Ok(match stored {
                // Opened by its own stored key: exactly the return matched.
                Some(stored) => Answer::Existing(
                    existing_return(db, kind, &stored).map_err(host_error)?,
                    json!({ "year": year, "period": period, "key": stored_period(kind, &stored) }),
                ),
                // Start a return opens a new return for that period; for an
                // entry-numbered form, New return.
                None => {
                    // A stored key that names a day (`MMDD`, 101 or more)
                    // is offered only for a day the filer typed: an untyped
                    // day is the constructor's, and the return it would
                    // start must stay undated (D8c). On a form with a
                    // trigger date the day counts only when the host itself
                    // dated this sample from its typed parts just above
                    // (`mark_trigger_date`; the sample is built here, so its
                    // flag is the host's), and the key is recorded against
                    // this sample draft, which only that open consumes. A
                    // form whose answer opens nothing (entry-numbered) gets
                    // no offer.
                    let has_trigger =
                        !bir_core::forms::event_trigger::trigger_paths(code).is_empty();
                    let day_typed = typed.day.is_some()
                        && (!has_trigger || draft["trigger_date_entered"] == true);
                    let new_key = stored_period(kind, &draft).filter(|key| *key < 101 || day_typed);
                    let opens = if numbered {
                        Value::Null
                    } else {
                        let issued_from = new_key
                            .filter(|key| has_trigger && *key >= 101)
                            .and_then(|key| {
                                let sample = draft_key(kind, &draft)?;
                                issued_offers().insert((sample.clone(), year, key));
                                Some(sample.2)
                            });
                        json!({
                            "year": year,
                            "period": period,
                            "key": null,
                            "new_key": new_key,
                            "new_key_from": issued_from,
                        })
                    };
                    Answer::Fresh(draft, year, period, opens)
                }
            })
        })?,
    };
    Ok(async move {
        let answer = match answer {
            Answer::Incomplete => json!({ "complete": false }),
            Answer::Existing(existing, opens) => json!({
                "complete": true,
                "existing": existing,
                "opens": opens,
            }),
            Answer::Fresh(draft, year, period, opens) => {
                let build = SampleBuild { other: None };
                let from_profile = draft.clone();
                let mut sample = on_large_stack(move || {
                    opened_json(
                        kind,
                        year,
                        period,
                        draft,
                        from_profile,
                        Some(build),
                        BTreeSet::new(),
                    )
                })
                .and_then(|result| result)
                .map_err(host_error)?;
                // A period part with no box in the field map (0605's quarter
                // ticks) still shows what the filer set.
                let def = kind.definition();
                for (key, _) in sample_period_parts(kind) {
                    let empty = sample["values"][&key].as_str().is_none_or(str::is_empty);
                    let unbound = !def.bindings.contains_key(&key);
                    if let (true, Some(value)) = (empty || unbound, raw_parts.get(&key)) {
                        sample["values"][&key] = value.clone();
                    }
                }
                json!({
                    "complete": true,
                    "sample": sample,
                    "opens": opens,
                })
            }
        };
        Ok(json(answer))
    })
}

/// Words of a period or date box's key or draft path.
const PERIOD_WORDS: [&str; 7] = ["year", "month", "quarter", "qtr", "date", "day", "period"];
/// Dates that are facts about the taxpayer, kept in a sample: a birth date,
/// a date of incorporation, the start of the business.
const PROFILE_DATE_WORDS: [&str; 3] = ["birth", "incorporat", "start"];

/// The draft paths a box writes (its own binding, else its item's group box).
fn bound_paths<'a>(def: &'a AgentFormDef, key: &str) -> Vec<&'a str> {
    let bound = def.bindings.get(key).or_else(|| {
        def.box_def(key)
            .and_then(|entry| entry.group.as_deref())
            .and_then(|group| def.bindings.get(group))
    });
    match bound.map(|bound| &bound.binding) {
        Some(
            Binding::Text { path, .. } | Binding::Amount { path, .. } | Binding::Whole { path, .. },
        ) => vec![path.as_str()],
        Some(Binding::Choice { options }) => options
            .iter()
            .flat_map(|option| option.set.keys().map(String::as_str))
            .collect(),
        None => Vec::new(),
    }
}

/// Whether a draft path is one of [`agent::PERIOD_FIELDS`] (`/taxable_year`,
/// `/year_end_month`, `/is_short_period`, `/quarter`).
fn is_period_path(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|leaf| agent::PERIOD_FIELDS.contains(&leaf))
}

/// The period and date boxes a Form library sample shows blank: a box bound
/// to a period path ([`is_period_path`]), a box whose value moves with the
/// year and period the draft is built for (`here` against `other`, such as a
/// due date), and a period-named box with no binding. Amounts, boxes the
/// profile fills and the taxpayer's own dates (birth, incorporation) keep
/// their values.
fn sample_blank_keys(kind: AgentFormKind, here: &Value, other: &Value) -> Vec<String> {
    let def = kind.definition();
    let Some(form) = schema_entry(kind.form_code()) else {
        return Vec::new();
    };
    let profile: BTreeSet<String> = def
        .boxes
        .iter()
        .filter(|entry| agent::is_profile_box(def, entry))
        .map(|entry| entry.key.clone())
        .chain(
            agent::occurrence_aliases(kind)
                .into_iter()
                .filter(|(_, official)| agent::has_profile_lock(def, official))
                .map(|(key, _)| key.clone()),
        )
        .collect();
    let has_word = |text: &str, list: &[&str]| {
        let text = text.to_ascii_lowercase();
        list.iter().any(|word| text.contains(word))
    };
    let blank = |key: &str, t: &str| {
        let name = key.split_once(':').map_or(key, |(_, name)| name);
        let paths = bound_paths(def, key);
        let amount = t == "money"
            || matches!(
                def.bindings.get(key).map(|bound| &bound.binding),
                Some(Binding::Amount { .. })
            );
        if amount
            || profile.contains(key)
            || has_word(name, &PROFILE_DATE_WORDS)
            || paths.iter().any(|path| has_word(path, &PROFILE_DATE_WORDS))
        {
            return false;
        }
        let shown = |values: &Value| values[key].as_str().unwrap_or("").to_string();
        let moves = !shown(here).is_empty() && shown(here) != shown(other);
        let named = paths.is_empty()
            && has_word(name, &PERIOD_WORDS)
            && ["sel", "int", "radio", "text", "date"].contains(&t);
        paths.iter().any(|path| is_period_path(path)) || moves || named
    };
    let mut keys = Vec::new();
    let items = form["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array().into_iter().flatten());
    for item in items {
        for field in item["f"].as_array().into_iter().flatten() {
            if let (Some(key), Some(t)) = (field["k"].as_str(), field["t"].as_str())
                && blank(key, t)
            {
                keys.push(key.to_string());
            }
        }
        let cols = item["cols"].as_array();
        for row in item["keys"].as_array().into_iter().flatten() {
            for (c, key) in row.as_array().into_iter().flatten().enumerate() {
                let t = cols
                    .and_then(|cols| cols.get(c))
                    .and_then(|col| col["t"].as_str());
                if let (Some(key), Some(t)) = (key.as_str(), t)
                    && blank(key, t)
                {
                    keys.push(key.to_string());
                }
            }
        }
    }
    keys
}

/// Show a sample's held boxes blank, and hold back the messages that judge
/// the period the sample was only built for: any message naming a held box
/// (held by key, not by item). Once the filer completes the period the
/// sample is rebuilt for it and nothing is held.
fn blank_sample(blank: &[String], values: &mut Value, errors: &mut Value) {
    if blank.is_empty() {
        return;
    }
    if let Value::Object(map) = values {
        for key in blank {
            if let Some(value) = map.get_mut(key) {
                *value = Value::String(String::new());
            }
        }
    }
    let held: BTreeSet<&str> = blank.iter().map(String::as_str).collect();
    if let Value::Array(list) = errors {
        list.retain(|error| {
            !error["keys"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|key| held.contains(key))
        });
    }
}

/// What a sample's held box (a due date, a period-derived line) says while
/// the period is not set.
const SAMPLE_NEEDS: &str = "Shows once the period is set";

/// Per-transaction forms whose returns are numbered by entry (1, 2, ...)
/// rather than keyed by their date: a typed date cannot match a stored one,
/// and Start a return opens New return.
const NUMBERED_FORMS: [&str; 7] = ["0605", "1606", "1706", "1707", "1707A", "1800", "1801"];

/// Period boxes the form computes although nothing marks them computed:
/// 1707A's year-end day is the last day of its year-end month. Never a part
/// a sample's filer sets; shut in a sample with its reason.
const DERIVED_PERIOD_BOXES: [&str; 1] = ["frm1707Av2021:txtI1YearEndDay"];

/// One part of a return's period, as a sample's filer types it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PeriodPart {
    Year,
    /// The month the return is for (a monthly or per-transaction return).
    Month,
    /// The month a fiscal year ends (an annual or quarterly return).
    YearEndMonth,
    Day,
    /// One quarter's tick box or radio.
    Quarter(u8),
    /// One box holding a whole date (MM/DD/YYYY).
    Date,
}

impl PeriodPart {
    fn name(self) -> &'static str {
        match self {
            Self::Year => "year",
            Self::Month => "month",
            Self::YearEndMonth => "year_end_month",
            Self::Day => "day",
            Self::Quarter(_) => "quarter",
            Self::Date => "date",
        }
    }
}

/// A form's period parts, the boxes a sample's filer sets its period with:
/// on-screen boxes bound (themselves or through their item's group box) to
/// a period field ([`agent::PERIOD_FIELDS`]), or, with no binding, named for
/// one (`txtPg1I1Month`, `qtr_1`). Due dates, "from/to" ranges and the
/// short-period answer are not parts: they follow the period.
fn sample_period_parts(kind: AgentFormKind) -> Vec<(String, PeriodPart)> {
    let def = kind.definition();
    let Some(form) = schema_entry(kind.form_code()) else {
        return Vec::new();
    };
    let frequency = bir_core::forms::find_form(kind.form_code())
        .map(|form| form.frequency.clone())
        .unwrap_or(FilingFrequency::Annual);
    let year_end = matches!(
        frequency,
        FilingFrequency::Annual | FilingFrequency::Quarterly
    );
    let digit = |name: &str| {
        name.chars()
            .rev()
            .find(|c| c.is_ascii_digit())
            .and_then(|c| c.to_digit(10))
            .and_then(|d| u8::try_from(d).ok())
            .filter(|d| (1..=4).contains(d))
    };
    let classify = |key: &str, t: &str, first_part: bool| -> Option<PeriodPart> {
        let name = key
            .split_once(':')
            .map_or(key, |(_, name)| name)
            .to_ascii_lowercase();
        if name.contains("due")
            || name.contains("from")
            || name.contains("to")
                && ["tomonth", "today", "toyear", "tono", "to_"]
                    .iter()
                    .any(|w| name.contains(w))
            || name.contains("period")
            || PROFILE_DATE_WORDS.iter().any(|w| name.contains(w))
        {
            return None;
        }
        // A computed box (1707A's year-end day) shows its value; it is not
        // something the filer sets.
        if DERIVED_PERIOD_BOXES.contains(&key)
            || def
                .box_def(key)
                .is_some_and(|entry| entry.computed || entry.required == "computed")
        {
            return None;
        }
        // One part of the transaction's own date, kept whole in the draft.
        // Any other date (1604C's refund date) is an answer, not the period.
        if let Some(Binding::Text {
            path,
            part: Some(part),
            ..
        }) = def.bindings.get(key).map(|bound| &bound.binding)
        {
            if path != "/transaction_date" {
                return None;
            }
            return Some(match part {
                agent::DatePart::Month => PeriodPart::Month,
                agent::DatePart::Day => PeriodPart::Day,
                agent::DatePart::Year => PeriodPart::Year,
            });
        }
        let paths = bound_paths(def, key);
        let leaf = |path: &str| path.rsplit('/').next().unwrap_or("").to_string();
        let leaves: Vec<String> = paths.iter().map(|path| leaf(path)).collect();
        if !paths.is_empty() {
            // The return's own period is a top-level field; a schedule row's
            // year (`/nolco/0/year`) is an entry, not the period.
            if paths.iter().any(|path| path.matches('/').count() > 1) {
                return None;
            }
            let one = |names: &[&str]| leaves.iter().all(|l| names.contains(&l.as_str()));
            return if one(&["quarter"]) {
                digit(&name).map(PeriodPart::Quarter)
            } else if one(&[
                "year",
                "taxable_year",
                "transaction_year",
                "year_end_year",
                "donation_year",
                "death_year",
            ]) {
                Some(PeriodPart::Year)
            } else if one(&["year_end_month"]) {
                Some(PeriodPart::YearEndMonth)
            } else if one(&[
                "month",
                "transaction_month",
                "donation_month",
                "death_month",
            ]) {
                Some(if year_end {
                    PeriodPart::YearEndMonth
                } else {
                    PeriodPart::Month
                })
            } else if one(&[
                "day",
                "transaction_day",
                "year_end_day",
                "donation_day",
                "death_day",
            ]) {
                Some(PeriodPart::Day)
            } else if one(&["transaction_date"]) {
                Some(PeriodPart::Date)
            } else {
                None
            };
        }
        // A box with no binding is a period part only where the return names
        // its period, in the form's first part (not a schedule's year column).
        if !first_part {
            return None;
        }
        if name.contains("quarter") || name.contains("qtr") {
            return digit(&name).map(PeriodPart::Quarter);
        }
        if name.contains("month") {
            return Some(
                if year_end || name.contains("yearend") || name.contains("yrend") {
                    PeriodPart::YearEndMonth
                } else {
                    PeriodPart::Month
                },
            );
        }
        if name.contains("year") {
            return Some(PeriodPart::Year);
        }
        if name.contains("day") && t != "date" {
            return Some(PeriodPart::Day);
        }
        None
    };
    form["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .flat_map(|(index, part)| {
            part["items"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|item| item["f"].as_array().into_iter().flatten())
                .map(move |field| (index == 0, field))
        })
        .filter_map(|(first_part, field)| {
            let key = field["k"].as_str()?;
            let t = field["t"].as_str().unwrap_or("");
            if t == "hidden" || field["c"].as_bool() == Some(true) {
                return None;
            }
            classify(key, t, first_part).map(|part| (key.to_string(), part))
        })
        .collect()
}

/// The period a sample's filer typed, read from its period parts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TypedPeriod {
    year: Option<u16>,
    month: Option<u8>,
    year_end_month: Option<u8>,
    day: Option<u8>,
    quarter: Option<u8>,
}

/// A schema field's `m` (its length), when it has one.
fn field_length(code: &str, key: &str) -> Option<u64> {
    schema_entry(code)?["parts"]
        .as_array()?
        .iter()
        .flat_map(|part| part["items"].as_array().into_iter().flatten())
        .flat_map(|item| item["f"].as_array().into_iter().flatten())
        .find(|field| field["k"] == key)
        .and_then(|field| field["m"].as_u64())
}

fn read_typed_period(
    code: &str,
    parts: &[(String, PeriodPart)],
    typed: &Map<String, Value>,
) -> TypedPeriod {
    let text = |key: &str| match typed.get(key) {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "true".into(),
        _ => String::new(),
    };
    // `03 - March` and `3` both read as 3.
    let number = |text: &str| -> Option<u32> {
        let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    };
    let mut period = TypedPeriod::default();
    for (key, part) in parts {
        let value = text(key);
        if value.is_empty() {
            continue;
        }
        match part {
            PeriodPart::Year => {
                // All four digits, or both of a two-digit box: "2", "20" and
                // "202" are a year still being typed, never 2002 or 2020.
                // Only a two-digit box's year is in this century ("24" is
                // 2024); four digits are the year as typed, so "0020" is
                // year 20, out of range, never 2020.
                let digits = value.chars().filter(char::is_ascii_digit).count();
                let short = field_length(code, key) == Some(2) && digits == 2;
                let whole = digits == 4 || short;
                period.year = number(&value)
                    .filter(|_| whole && value.chars().all(|c| c.is_ascii_digit()))
                    .map(|year| if short { year + 2000 } else { year })
                    .filter(|year| (1900..=2100).contains(year))
                    .and_then(|year| u16::try_from(year).ok());
            }
            PeriodPart::Month => {
                period.month = number(&value)
                    .filter(|m| (1..=12).contains(m))
                    .and_then(|m| u8::try_from(m).ok());
            }
            PeriodPart::YearEndMonth => {
                period.year_end_month = number(&value)
                    .filter(|m| (1..=12).contains(m))
                    .and_then(|m| u8::try_from(m).ok());
            }
            PeriodPart::Day => {
                period.day = number(&value)
                    .filter(|d| (1..=31).contains(d))
                    .and_then(|d| u8::try_from(d).ok());
            }
            PeriodPart::Quarter(quarter) => {
                if value == "true" {
                    period.quarter = Some(*quarter);
                }
            }
            PeriodPart::Date => {
                let pieces: Vec<u32> = value
                    .split(['/', '-'])
                    .filter_map(|piece| piece.trim().parse().ok())
                    .collect();
                if let [month, day, year] = pieces[..] {
                    period.month = u8::try_from(month).ok().filter(|m| (1..=12).contains(m));
                    period.day = u8::try_from(day).ok().filter(|d| (1..=31).contains(d));
                    period.year = u16::try_from(year)
                        .ok()
                        .filter(|y| (1900..=2100).contains(y));
                }
            }
        }
    }
    period
}

/// The year and page period (as `screen_form_open` takes them) a typed
/// period completes, or `None` while a part the form's frequency needs is
/// missing: monthly, month and year; quarterly, the quarter (or a month
/// inside it) and year; annual, the year; per transaction, its year and,
/// where the form has them, month and day.
fn complete_period(
    kind: AgentFormKind,
    parts: &[(String, PeriodPart)],
    typed: &TypedPeriod,
) -> Option<(u16, u8)> {
    let code = kind.form_code();
    let year = typed.year?;
    let has = |want: fn(&PeriodPart) -> bool| parts.iter().any(|(_, part)| want(part));
    let frequency = bir_core::forms::find_form(code)
        .map(|form| form.frequency.clone())
        .unwrap_or(FilingFrequency::Annual);
    let period = match frequency {
        FilingFrequency::Monthly => typed.month?,
        FilingFrequency::Quarterly => match (typed.quarter, typed.month) {
            (Some(quarter), _) => quarter,
            (None, Some(month)) if !has(|p| matches!(p, PeriodPart::Quarter(_))) => {
                (month - 1) / 3 + 1
            }
            _ => return None,
        },
        FilingFrequency::Annual => 0,
        FilingFrequency::OpenEnded => {
            if has(|p| matches!(p, PeriodPart::Month | PeriodPart::Date)) && typed.month.is_none() {
                return None;
            }
            if has(|p| matches!(p, PeriodPart::Day | PeriodPart::Date)) && typed.day.is_none() {
                return None;
            }
            if has(|p| matches!(p, PeriodPart::Quarter(_))) && typed.quarter.is_none() {
                return None;
            }
            if NUMBERED_FORMS.contains(&code) {
                1
            } else {
                typed.month.or(typed.quarter).unwrap_or(1)
            }
        }
    };
    // A form whose trigger date is its identity (2200AN, 2200S: the stored
    // key is the date) needs the day too: a period without it would start
    // a return on the constructor's day.
    let identity = identity_trigger_fields(kind);
    let identity_day = parts.iter().any(|(key, part)| {
        matches!(part, PeriodPart::Day | PeriodPart::Date)
            && trigger_fields_of_box(kind, key)
                .iter()
                .any(|field| identity.contains(field))
    });
    if identity_day && typed.day.is_none() {
        return None;
    }
    page_period(code, i64::from(period))
        .ok()
        .map(|period| (year, period))
}

/// Write every typed period part into a draft the host builds for that
/// period (a library sample's rebuild, a new return for a date), through
/// [`agent::write_period_box`]: the host building its own draft, never a
/// page's edit. A quarter with no box of its own goes into the draft's
/// `/quarter` (0605). A refusal is an error, never skipped.
fn write_typed_period(
    kind: AgentFormKind,
    parts: &[(String, PeriodPart)],
    typed: &TypedPeriod,
    draft: &mut Value,
) -> Result<(), String> {
    let def = kind.definition();
    for (key, part) in parts {
        let value = match part {
            PeriodPart::Year => typed.year.map(|year| year.to_string()),
            PeriodPart::Month => typed.month.map(|month| format!("{month:02}")),
            PeriodPart::YearEndMonth => typed.year_end_month.map(|month| format!("{month:02}")),
            PeriodPart::Day => typed.day.map(|day| format!("{day:02}")),
            PeriodPart::Date => match (typed.month, typed.day, typed.year) {
                (Some(month), Some(day), Some(year)) => Some(format!("{month:02}/{day:02}/{year}")),
                _ => None,
            },
            PeriodPart::Quarter(quarter) => match typed.quarter {
                Some(ticked) if ticked == *quarter => Some("true".to_string()),
                _ => None,
            },
        };
        let Some(value) = value else {
            continue;
        };
        if !def.bindings.contains_key(key) {
            if let (PeriodPart::Quarter(quarter), Some(Value::Number(_))) =
                (part, draft.pointer("/quarter"))
            {
                draft["quarter"] = Value::from(*quarter);
            }
            continue;
        }
        agent::write_period_box(kind, draft, key, &Value::from(value.clone()))
            .map_err(|error| format!("{key} = {value}: {error}"))?;
    }
    Ok(())
}

/// The period a stored return's key names: a transaction's `MMDD`, else a
/// quarter (2553), for a new return opened under that key.
fn typed_from_key(year: u16, key: i64) -> TypedPeriod {
    let mut typed = TypedPeriod {
        year: Some(year),
        ..TypedPeriod::default()
    };
    if key >= 101 {
        typed.month = u8::try_from(key / 100).ok();
        typed.day = u8::try_from(key % 100).ok();
    } else {
        typed.quarter = u8::try_from(key).ok();
    }
    typed
}

/// A period's words for the page: `March 2025`, `Q1 2025`, `2025`, or a
/// transaction's `03/16/2025`.
fn period_label(period: &FilingPeriod, year: u16) -> String {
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
    match period {
        FilingPeriod::Monthly(month) => match MONTHS.get(usize::from(*month).saturating_sub(1)) {
            Some(name) => format!("{name} {year}"),
            None => year.to_string(),
        },
        FilingPeriod::Quarterly(quarter) => format!("Q{quarter} {year}"),
        FilingPeriod::Annual => year.to_string(),
        FilingPeriod::OpenEnded(key) if *key >= 101 => {
            format!("{:02}/{:02}/{year}", key / 100, key % 100)
        }
        FilingPeriod::OpenEnded(key) => format!("No. {key}, {year}"),
    }
}

/// What a page needs to offer a stored return: its period and label, status,
/// when it was last saved and its total amount payable.
fn existing_return(db: &Database, kind: AgentFormKind, stored: &Value) -> Result<Value, String> {
    let identity = agent::identity(kind, stored)?;
    let total_payable = stored["id"]
        .as_i64()
        .and_then(|id| db.draft_amount_payable(id).ok().flatten());
    let updated_at = stored["updated_at"]
        .as_str()
        .or_else(|| stored["lifecycle"]["updated_at"].as_str())
        .unwrap_or("");
    // Draft: load it. Queued: view it while it waits. Reached BIR: view it,
    // or amend it where the form has an amended-return answer (never a
    // Paid return, which the app cannot revert).
    let amend = agent::amended_copy(kind, stored).is_ok();
    let mut actions = match identity.status {
        FilingStatus::Draft => vec!["load"],
        _ => vec!["view"],
    };
    if amend {
        actions.push("amend");
    }
    actions.push("keep");
    let stamp = |name: &str| lifecycle_text(stored, name).map(str::to_string);
    Ok(json!({
        "actions": actions,
        "submitted_at": stamp("submitted_at"),
        "submitted_dry_run": lifecycle_flag(stored, "submitted_dry_run"),
        "confirmed_at": stamp("confirmed_at"),
        "form_code": kind.form_code(),
        "year": identity.taxable_year,
        "period": bir_core::forms::queueable::period_column(&identity.period),
        "label": period_label(&identity.period, identity.taxable_year),
        "status": status_name(&identity.status),
        "updated_at": updated_at,
        "total_payable": total_payable,
    }))
}

/// "Use profile values" (see [`use_profile_values`]): the draft the page
/// holds with every unedited profile box at the profile's value, answered
/// like a fill. With `facts` (a card's Save), only the fields those facts
/// fill move ([`fact_asks::take_facts`]). Nothing is saved: the page saves it. A 2551Q also takes
/// the profile's annual income-tax election for its taxable year
/// (`Form2551QDraft::sync_with_profile`): the page's Item 13 question calls
/// this right after `record_income_tax_election` writes it.
fn screen_form_use_profile(arguments: &HostArguments) -> HostResult {
    let kind = kind_of(arguments.string(0)?)?;
    let year =
        u16::try_from(arguments.integer(1)?).map_err(|_| host_error("year is out of range"))?;
    let period = page_period(kind.form_code(), arguments.integer(2)?).map_err(host_error)?;
    let mut draft = draft_argument(arguments, 3)?;
    let sample = take_sample_mark(&mut draft);
    let amendment = take_amendment_mark(&mut draft);
    if agent::identity(kind, &draft).map_err(host_error)?.status != FilingStatus::Draft {
        return Err(host_error("this return is no longer a draft"));
    }
    let tin = agent::identity(kind, &draft).map_err(host_error)?.tin;
    // Facts the page just answered from its cards: the boxes they fill take
    // the profile's answer, whoever wrote them before.
    let answered: Vec<bir_core::tax_profile::Fact> = match arguments.get(4).map(to_json) {
        Some(Value::Array(facts)) => facts
            .iter()
            .filter_map(|fact| serde_json::from_value(fact.clone()).ok())
            .collect(),
        _ => Vec::new(),
    };
    let (profile, from_profile, facts) = with_database(|db| {
        let profile = db
            .get_profile_for_year(&tin, year)
            .map_err(|error| host_error(error.to_string()))?
            .ok_or_else(|| host_error(format!("no taxpayer profile with TIN {tin}")))?;
        let from_profile =
            load_draft(db, kind, &profile, year, period, true, None).map_err(host_error)?;
        // The penalties take the year's EOPT tier as it is now.
        if !answered.is_empty() {
            reapply_penalty_context(db, kind, &mut draft).map_err(host_error)?;
        }
        let facts = fact_asks::context_of(db, kind, &draft);
        Ok((profile, from_profile, facts))
    })?;
    // A card's Save brings only its own fact onto the return (B6); "Use
    // profile values" brings every profile box the filer did not edit.
    if answered.is_empty() {
        use_profile_values(kind, &mut draft, &from_profile).map_err(host_error)?;
    } else {
        let kept = edited_profile_paths(kind, &draft);
        fact_asks::take_facts(kind, &mut draft, &from_profile, &answered, &kept);
    }
    if kind == AgentFormKind::Form2551Q {
        draft = out_of_line(|| {
            let mut typed: bir_core::forms::form_2551q::Form2551QDraft =
                serde_json::from_value(draft).map_err(|error| host_error(error.to_string()))?;
            typed.sync_with_profile(&profile);
            serde_json::to_value(typed).map_err(|error| host_error(error.to_string()))
        })?;
    }
    agent::compute(kind, &mut draft).map_err(host_error)?;
    let values = values_json(kind, &draft).map_err(host_error)?;
    let options = catalogs::options(kind, &draft);
    let penalty_groups = penalties::json(kind, &draft);
    let pool_texts = combs::pool_texts(kind, &draft);
    // What the cards still ask once the profile is as it is now.
    let asks = match (&sample, &facts) {
        (None, Some(facts)) => fact_asks::asks(kind, facts),
        _ => json!([]),
    };
    put_sample_mark(&mut draft, sample.as_ref());
    put_amendment_mark(&mut draft, amendment);
    Ok(json(json!({
        "draft": draft,
        "values": values,
        "options": options,
        "rejected": {},
        "penalties": penalty_groups,
        "pools": pool_texts,
        "asks": asks,
        "profile_prerequisites": profile_prerequisites::of(kind, &draft).map_err(host_error)?,
    })))
}

/// Draft row-list path and row index one bound cell writes, when its binding
/// names a concrete row (`/schedule/0/amount`). Custom row editors often have
/// no binding; their rows are located by the probe below.
fn row_location_from_binding(kind: AgentFormKind, key: &str) -> Option<(String, usize)> {
    let def = kind.definition();
    let bound = def.bindings.get(key)?;
    let paths: Vec<&str> = match &bound.binding {
        Binding::Text { path, .. } | Binding::Amount { path, .. } | Binding::Whole { path, .. } => {
            vec![path.as_str()]
        }
        Binding::Choice { options } => options
            .iter()
            .flat_map(|option| option.set.keys().map(String::as_str))
            .collect(),
    };
    for path in paths {
        let segments: Vec<&str> = path.split('/').skip(1).collect();
        for at in 0..segments.len() {
            let Ok(index) = segments[at].parse::<usize>() else {
                continue;
            };
            let list = if at == 0 {
                "/".to_string()
            } else {
                format!("/{}", segments[..at].join("/"))
            };
            if def.rows.contains_key(&list) {
                return Some((list, index));
            }
        }
    }
    None
}

/// Number of scalar leaves that differ, used only to locate the row a probe
/// write touched. Array length differences count heavily because compaction
/// makes every shifted row differ even when one cell caused it.
fn json_change_score(before: &Value, after: &Value) -> usize {
    if before == after {
        return 0;
    }
    if let (Value::Number(a), Value::Number(b)) = (before, after)
        && a.as_f64() == b.as_f64()
    {
        return 0;
    }
    match (before, after) {
        (Value::Object(a), Value::Object(b)) => {
            let keys: BTreeSet<&str> = a
                .keys()
                .map(String::as_str)
                .chain(b.keys().map(String::as_str))
                .collect();
            keys.into_iter()
                .map(|key| match (a.get(key), b.get(key)) {
                    (Some(x), Some(y)) => json_change_score(x, y),
                    _ => 1,
                })
                .sum()
        }
        (Value::Array(a), Value::Array(b)) => {
            let shared = a.len().min(b.len());
            let changed: usize = (0..shared)
                .map(|index| json_change_score(&a[index], &b[index]))
                .sum();
            changed + a.len().abs_diff(b.len()) * 20
        }
        _ => 1,
    }
}

/// Locate the backing row a probe blank write changed. The row with the most
/// changed leaves is the target; ties take the earlier row, which is also the
/// compaction point when every shifted row below it differs. The score only
/// chooses between unrelated row lists.
fn locate_row_mutation(
    kind: AgentFormKind,
    before: &Value,
    probe: &Value,
) -> Option<(String, usize)> {
    let mut best: Option<(usize, String, usize)> = None;
    for path in kind.definition().rows.keys() {
        let Some(a) = before.pointer(path).and_then(Value::as_array) else {
            continue;
        };
        let Some(b) = probe.pointer(path).and_then(Value::as_array) else {
            continue;
        };
        if a == b {
            continue;
        }
        let shared = a.len().min(b.len());
        let mut changed: Option<(usize, usize)> = None;
        for index in 0..shared {
            let score = json_change_score(&a[index], &b[index]);
            if score == 0 {
                continue;
            }
            let replace = match changed {
                None => true,
                Some((best_index, best_score)) => {
                    score > best_score || (score == best_score && index < best_index)
                }
            };
            if replace {
                changed = Some((index, score));
            }
        }
        let (index, score) = changed.unwrap_or((shared, 0));
        let score = score + usize::from(a.len() != b.len()) * 1000;
        if score == 0 {
            continue;
        }
        let replace = match best.as_ref() {
            None => true,
            Some((best_score, _, best_index)) => {
                score > *best_score || (score == *best_score && index < *best_index)
            }
        };
        if replace {
            best = Some((score, path.clone(), index));
        }
    }
    best.map(|(_, path, index)| (path, index))
}

/// Remove `index` from the draft row list `path` (a JSON pointer to an array),
/// and any raw editor buffers keyed by that row's stable instance id.
fn remove_draft_row(
    kind: AgentFormKind,
    draft: &mut Value,
    path: &str,
    index: usize,
) -> Result<(), String> {
    let instance_id = draft
        .pointer(path)
        .and_then(Value::as_array)
        .and_then(|rows| rows.get(index))
        .and_then(|row| row["instance_id"].as_str().map(str::to_string));
    let rows = draft
        .pointer_mut(path)
        .and_then(Value::as_array_mut)
        .ok_or_else(|| format!("draft has no removable rows at `{path}`"))?;
    if index >= rows.len() {
        return Err(format!("row {} of `{path}` is not in the draft", index + 1));
    }
    rows.remove(index);
    if kind == AgentFormKind::Queueable(QueueableKind::Form2550Q)
        && let Some(instance_id) = instance_id
    {
        let family = match path {
            "/schedule_1" => Some(bir_core::forms::form_2550q::Form2550QRowFamily::Schedule1),
            "/schedule_3" => Some(bir_core::forms::form_2550q::Form2550QRowFamily::Schedule3),
            "/schedule_4" => Some(bir_core::forms::form_2550q::Form2550QRowFamily::Schedule4),
            "/item_19_additional_rows" => {
                Some(bir_core::forms::form_2550q::Form2550QRowFamily::Item19Additional)
            }
            "/item_42_additional_rows" => {
                Some(bir_core::forms::form_2550q::Form2550QRowFamily::Item42Additional)
            }
            "/item_47_additional_rows" => {
                Some(bir_core::forms::form_2550q::Form2550QRowFamily::Item47Additional)
            }
            "/item_56_additional_rows" => {
                Some(bir_core::forms::form_2550q::Form2550QRowFamily::Item56Additional)
            }
            _ => None,
        };
        if let Some(family) = family {
            let mut raw: bir_core::forms::form_2550q::Form2550QRawEditorState =
                if draft.get("raw_editor_state").is_none_or(Value::is_null) {
                    Default::default()
                } else {
                    serde_json::from_value(draft["raw_editor_state"].clone())
                        .map_err(|error| error.to_string())?
                };
            let instance = bir_core::forms::form_2550q::StableInstanceId::parse(instance_id)
                .map_err(|error| error.to_string())?;
            raw.remove_repeated_row(family, &instance);
            draft["raw_editor_state"] =
                serde_json::to_value(raw).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn with_row_removed(result: HostResult, removed: bool) -> HostResult {
    result.map(|mut value| {
        if let HostValue::Object(entries) = &mut value {
            for (key, entry) in entries.iter_mut() {
                if key == "removes" {
                    *entry = HostValue::Null;
                }
            }
            entries.push(("row_removed".to_string(), HostValue::Bool(removed)));
        }
        value
    })
}

/// The page's Delete row operation. The host locates the backing row once —
/// by applying blank writes to a throwaway probe through the same row editors
/// the page uses, with a concrete binding as the fallback for a row whose
/// visible cells are already blank — then removes that row object from the
/// original draft. Hidden and computed fields travel with the object because
/// no per-cell write is committed.
fn screen_form_remove_row(arguments: &HostArguments) -> HostResult {
    let kind = kind_of(arguments.string(0)?)?;
    let draft = draft_argument(arguments, 1)?;
    if agent::identity(kind, &draft).map_err(host_error)?.status != FilingStatus::Draft {
        return Err(host_error("Only a draft's rows can be deleted."));
    }
    let row_keys: Vec<String> = arguments
        .value(2)?
        .as_array()
        .ok_or_else(|| host_error("row_keys must be an array of keys"))?
        .iter()
        .filter_map(|key| key.as_str().map(str::to_string))
        .collect();
    if row_keys.is_empty() {
        return Err(host_error("row_keys must name the row's cells"));
    }

    // Prepare the base before probing: `apply_screen_edits` does the same
    // migration, and comparing a prepared probe with an unprepared base can
    // make the wrong row win the change-score tie (2551Q then deletes row 0).
    let mut base = draft.clone();
    agent::prepare_for_writes(kind, &mut base).map_err(host_error)?;
    // A row with a live-locked cell is not removable: deleting it would
    // bypass the same lock that refuses a write to that cell.
    for key in &row_keys {
        if let Some(reason) = agent::draft_locks::draft_lock(kind, &base, key, None) {
            return Err(host_error(reason));
        }
    }
    // Probe first: a custom row editor owns the visible slot -> backing row mapping, and a
    // static binding can describe the paper slot rather than that mapping. Binding paths are
    // the fallback for a row whose visible cells are already blank but whose hidden values exist.
    let mut location = None;
    let mut probe = base.clone();
    let unlocked = BTreeSet::new();
    for key in &row_keys {
        let before_step = probe.clone();
        let mut single = Map::new();
        single.insert(key.clone(), Value::String(String::new()));
        let _ = apply_screen_edits(kind, &mut probe, &single, true, &unlocked)?;
        if let Some(found) = locate_row_mutation(kind, &before_step, &probe) {
            location = Some(found);
            break;
        }
    }
    if location.is_none() {
        location = row_keys
            .iter()
            .find_map(|key| row_location_from_binding(kind, key));
    }
    let Some((path, index)) = location else {
        // A row can be only tentative input: the page opened its drawer and the host refused
        // every cell, so no backing object exists to remove. Clearing those visible cells is
        // safe here because there is no row below them that could be shifted under the writes.
        let mut blanks = Map::new();
        for key in &row_keys {
            blanks.insert(key.clone(), Value::String(String::new()));
        }
        let clear_arguments = HostArguments::new(vec![
            arguments.value(0)?.clone(),
            arguments.value(1)?.clone(),
            json(Value::Object(blanks)),
        ]);
        return with_row_removed(screen_form_fill(&clear_arguments), false);
    };
    let backing_exists = base
        .pointer(&path)
        .and_then(Value::as_array)
        .is_some_and(|rows| index < rows.len());
    if !backing_exists {
        // The binding names the paper slot, but nothing was ever stored there:
        // the drawer is holding only refused/tentative input. Clear that input;
        // with no backing row there is also no row below that could shift.
        let mut blanks = Map::new();
        for key in &row_keys {
            blanks.insert(key.clone(), Value::String(String::new()));
        }
        let clear_arguments = HostArguments::new(vec![
            arguments.value(0)?.clone(),
            arguments.value(1)?.clone(),
            json(Value::Object(blanks)),
        ]);
        return with_row_removed(screen_form_fill(&clear_arguments), false);
    }
    let mut removed = base.clone();
    remove_draft_row(kind, &mut removed, &path, index).map_err(host_error)?;
    agent::identity(kind, &removed).map_err(|error| {
        host_error(format!(
            "Removing row {} of `{path}` does not fit this form's draft: {error}",
            index + 1
        ))
    })?;

    let fill_arguments = HostArguments::new(vec![
        arguments.value(0)?.clone(),
        json(removed),
        HostValue::Object(Vec::new()),
    ]);
    with_row_removed(screen_form_fill(&fill_arguments), true)
}

fn screen_form_fill(arguments: &HostArguments) -> HostResult {
    let kind = kind_of(arguments.string(0)?)?;
    let mut draft = draft_argument(arguments, 1)?;
    let sample = take_sample_mark(&mut draft);
    let clearance_report_id = clearance_report_id(&draft);
    let amendment = take_amendment_mark(&mut draft);
    let edits = arguments
        .value(2)?
        .as_object()
        .ok_or_else(|| host_error("edits must be an object of key -> value"))?;
    let editable = agent::identity(kind, &draft).map_err(host_error)?.status == FilingStatus::Draft;
    let edits: Map<String, Value> = edits.iter().map(|(k, v)| (k.clone(), to_json(v))).collect();
    let no_key_written = bir_core::forms::agent::draft_locks::previous_payment::spec(kind)
        .is_some_and(|spec| edits.contains_key(spec.no_key));
    let unlocked = unlocked_argument(arguments, 3);
    // A sample's period is set with `screen_form_sample_period`, never by a
    // fill: every writer here keeps the period locked.
    let before = draft.clone();
    let signature = penalty_signature(kind, &draft);
    // The answers an agent's fill dropped (its `ask`), dropped here too before
    // the edits: the page saves its whole draft, and would store them again.
    let mut forgotten = Map::new();
    if editable {
        for key in unlocked_argument(arguments, 4) {
            if let Err(why) = agent::forget(kind, &mut draft, &key) {
                forgotten.insert(key, Value::String(why));
            }
        }
    }
    let mut rejected = apply_screen_edits(kind, &mut draft, &edits, editable, &unlocked)?;
    rejected.extend(forgotten);
    if editable {
        // An added 2550Q row needs a stable row ID before it is saved; the
        // same step opening a draft runs.
        if kind == AgentFormKind::Queueable(QueueableKind::Form2550Q) {
            let mut typed: bir_core::forms::form_2550q::Form2550QDraft =
                serde_json::from_value(draft.clone()).map_err(|e| host_error(e.to_string()))?;
            bir_core::form_rules::prepare_form_2550q_live_row_identities(&mut typed).map_err(
                |e| host_error(format!("the 2550Q draft's row identities are unsafe: {e}")),
            )?;
            draft = serde_json::to_value(typed).map_err(|e| host_error(e.to_string()))?;
        }
        // A write that moved the record its penalties resolve from (a typed
        // transaction date) resolves them again as the open did — never the
        // due date the earlier state gave (decision P5-9).
        if penalty_signature(kind, &draft) != signature {
            with_database(|db| {
                reapply_penalty_context(db, kind, &mut draft).map_err(HostError::new)
            })?;
        }
        if bir_core::forms::agent::draft_locks::previous_payment::spec(kind).is_some() {
            let closes_previous_payment =
                bir_core::forms::agent::draft_locks::previous_payment::moved_amended_yes_to_no(
                    &before, &draft,
                ) || no_key_written;
            bir_core::forms::agent::draft_locks::previous_payment::clear_on_no_radio(
                kind,
                &mut draft,
                closes_previous_payment,
            );
        }
        agent::compute(kind, &mut draft).map_err(host_error)?;
    }
    let mut values = values_json(kind, &draft).map_err(host_error)?;
    let options = catalogs::options(kind, &draft);
    // A held box the filer typed into (a schedule's month) shows what they
    // typed; the rest stays held until the period is set.
    let sample = sample.map(|mut mark| {
        mark.blank
            .retain(|key| !edits.contains_key(key) || rejected.contains_key(key));
        blank_sample(&mark.blank, &mut values, &mut Value::Null);
        mark
    });
    let penalty_groups = penalties::json(kind, &draft);
    let noted = notes_always(kind, &draft);
    let pool_texts = combs::pool_texts(kind, &draft);
    // What the filer typed that this edit removed: the page asks first (PR
    // 4's, PR 5's, PR 6's, PR 7's, PR 8's, PR 9's, PR 10's and PR 11's forms;
    // the integration merge chains PR 2's and
    // PR 3's below).
    let mut removes = removes(kind, &before, &draft, &edits);
    // Locks this fill opened or shut (PR 8: a folded 1702RT item, item 42;
    // PR 11: an excise return's penalties kept as entered, then computed),
    // each with its note; `null` opens the box. bir-core's, as the open's.
    let relocks = agent::live_locks(kind, &draft);
    let mut relock_notes: Map<String, Value> = relocks
        .iter()
        .map(|(key, lock)| {
            let note = lock.as_str().map_or(Value::Null, |reason| {
                json!(lock_note_for(kind.form_code(), key, reason))
            });
            (key.clone(), note)
        })
        .collect();
    // 2551Q Item 16's closing gate clears a typed amount in the model. The
    // one fill where an amount disappears says so once in the box's note;
    // a shut box that held nothing keeps the gate's own reason.
    if kind == AgentFormKind::Form2551Q {
        let item16 = bir_core::forms::agent::draft_locks::item16_2551q::KEY;
        let was = before["tax_paid_previous"].as_f64().unwrap_or(0.0);
        let now = draft["tax_paid_previous"].as_f64().unwrap_or(0.0);
        if was.abs() >= 0.005
            && now.abs() < 0.005
            && let Some(note) =
                bir_core::forms::agent::draft_locks::item16_2551q::cleared_note(&draft)
        {
            relock_notes.insert(item16.to_string(), json!(note));
        }
    }
    // When 1606's installment gate closes with installment-only values
    // typed, this one fill says that they were cleared. Item 21 is not in
    // the check: it is Item 28A's gross selling price, not a separate
    // installment amount.
    if kind.form_code() == "1606" {
        let cleared = bir_core::forms::agent::draft_locks::installment_1606::AMOUNT_FIELDS
            .iter()
            .any(|field| {
                before[field].as_f64().unwrap_or(0.0).abs() >= 0.005
                    && draft[field].as_f64().unwrap_or(0.0).abs() < 0.005
            });
        if cleared
            && bir_core::forms::agent::draft_locks::installment_1606::lock_reason(&draft).is_some()
        {
            for key in bir_core::forms::agent::draft_locks::installment_1606::KEYS {
                relock_notes.insert(
                    key.to_string(),
                    json!(bir_core::forms::agent::draft_locks::installment_1606::CLEARED_NOTE),
                );
            }
        }
    }
    if let Some(spec) = bir_core::forms::agent::draft_locks::previous_payment::spec(kind) {
        let was = before[spec.path].as_f64().unwrap_or(0.0);
        let now = draft[spec.path].as_f64().unwrap_or(0.0);
        // A removal question that already names this exact clearing is the
        // one announcement. It is still marked as reported below, so no
        // pending copy appears later; only the duplicate inline note is
        // suppressed. Judge the state transition rather than one key shape.
        let removal_already_says_it = removes.is_some()
            && bir_core::forms::agent::draft_locks::previous_payment::moved_amended_yes_to_no(
                &before, &draft,
            );
        if was.abs() >= 0.005
            && now.abs() < 0.005
            && !removal_already_says_it
            && bir_core::forms::agent::draft_locks::previous_payment::lock_reason(spec, &draft)
                .is_some()
        {
            relock_notes.insert(spec.key.to_string(), json!(spec.cleared));
        }
    }
    if kind.form_code() == "1601FQ" {
        use bir_core::forms::agent::draft_locks::schedule1_1601fq as gate;
        let clearances = gate::row_clearances(kind, &before, &draft);
        let event_text = gate::clearance_event(&clearances).map(|(_, text)| text);
        for clearance in clearances {
            if let (Some(row), Some(text)) =
                (gate::row_index(&before, &clearance.id), event_text.as_ref())
            {
                for key in gate::keys_for_row(row) {
                    relock_notes.insert(key, json!(text.clone()));
                }
            }
        }
    }
    let other_party_removal_acknowledged =
        removes.is_some() && edits.keys().any(|key| key.starts_with("frm2000:optParty_"));
    for clearance in bir_core::forms::agent::gated_rows::clearances(kind, &before, &draft) {
        // Item 10's removal question and its Undo toast already name this
        // exact clearing. The gate stays in inline_clearances below so the
        // transactional save marks that one showing seen; only this duplicate
        // inline note is suppressed.
        if other_party_removal_acknowledged && clearance.gate == "2000_other_party_name" {
            continue;
        }
        for key in clearance.keys {
            if relocks.contains_key(key) {
                relock_notes.insert(key.to_string(), json!(clearance.text.clone()));
            }
        }
    }
    let inline_clearances = inline_clearances_between(kind, &before, &draft);
    let clearance_generation = remember_inline_clearances(clearance_report_id, &inline_clearances);
    if let (Some(removal), Some(generation)) = (
        removes.as_mut().and_then(Value::as_object_mut),
        clearance_generation,
    ) {
        removal.insert("clearance_generation".to_string(), json!(generation));
        removal.insert("inline_clearances".to_string(), json!(inline_clearances));
    }
    put_sample_mark(&mut draft, sample.as_ref());
    put_amendment_mark(&mut draft, amendment);
    Ok(json(json!({
        "draft": draft,
        "values": values,
        "options": options,
        "rejected": rejected,
        "penalties": penalty_groups,
        "pools": pool_texts,
        "blank": sample.as_ref().map(|mark| mark.blank.clone()),
        // Rows the filer typed that this edit removed: the page asks first.
        "removes": removes,
        "relocks": relocks,
        "relock_notes": relock_notes,
        "notes_always": noted,
        "profile_prerequisites": profile_prerequisites::of(kind, &draft).map_err(host_error)?,
    })))
}

/// What the filer typed in `before` that `edits` removed from `after`, as the
/// page asks about before it applies them (`screen_form_fill`'s `removes`).
/// An agent's fill asks the same way before it stores its result.
pub(crate) fn removes(
    kind: AgentFormKind,
    before: &Value,
    after: &Value,
    edits: &Map<String, Value>,
) -> Option<Value> {
    rows_withholding::removes(kind, before, after, edits)
        .or_else(|| rows_monthly::removes(kind, before, after, edits))
        .or_else(|| rows_dst_pt_vat::removes(kind, before, after, edits))
        .or_else(|| rows_income_q::removes(kind, before, after, edits))
        .or_else(|| rows_1604::removes(kind, before, after, edits))
        .or_else(|| rows_annual_corporate::removes(kind, before, after, edits))
        .or_else(|| rows_annual_individual::removes(kind, before, after, edits))
        .or_else(|| rows_as_needed::removes(kind, before, after, edits))
        .or_else(|| rows_donor_estate::removes(kind, before, after, edits))
        .or_else(|| rows_excise::removes(kind, before, after, edits))
}

/// The reviewed reason a person sees on the form page when `key` is gated
/// shut on `draft` (corpus `enabled_when` conditions and host module gates).
/// Blank and untick writes are clears and are never refused by a gate,
/// except shut Item 21 of a 1606 (it writes Item 28A through their shared amount).
#[cfg(feature = "agent")]
pub(crate) fn page_gate_refusal(
    kind: AgentFormKind,
    draft: &Value,
    key: &str,
    value: &Value,
) -> Option<String> {
    let code = kind.form_code();
    // Item 21 is a copy of Item 28A's gross selling price: even a blank
    // write into the shut copy would clear the real 28A amount.
    if kind.form_code() == "1606"
        && key == "frm1606:txtSelling"
        && let Some(reason) =
            bir_core::forms::agent::draft_locks::installment_1606::lock_reason(draft)
    {
        return Some(reason.to_string());
    }
    if value.is_null()
        || value.as_str().is_some_and(agent::carry::is_blank_value)
        || value.as_f64() == Some(0.0)
        || is_unticked(value)
    {
        return None;
    }
    if kind == AgentFormKind::Form2551Q
        && key == bir_core::forms::agent::draft_locks::item16_2551q::KEY
        && let Some(reason) = bir_core::forms::agent::draft_locks::item16_2551q::lock_reason(draft)
    {
        return Some(reason.to_string());
    }
    if let Some(reason) = bir_core::forms::agent::gated_rows::lock_reason(kind, draft, key) {
        return Some(reason.to_string());
    }
    if kind.form_code() == "1606"
        && bir_core::forms::agent::draft_locks::installment_1606::KEYS.contains(&key)
        && let Some(reason) =
            bir_core::forms::agent::draft_locks::installment_1606::lock_reason(draft)
    {
        return Some(reason.to_string());
    }
    if let Some(spec) = bir_core::forms::agent::draft_locks::previous_payment::spec(kind)
        && key == spec.key
        && !bir_core::forms::agent::draft_locks::previous_payment::zero_write(value)
        && let Some(reason) =
            bir_core::forms::agent::draft_locks::previous_payment::lock_reason(spec, draft)
    {
        return Some(reason.to_string());
    }
    if kind.form_code() == "1601FQ"
        && bir_core::forms::agent::draft_locks::schedule1_1601fq::is_key(key)
        && bir_core::forms::agent::draft_locks::schedule1_1601fq::lock_reason(draft).is_some()
    {
        return Some(bir_core::forms::agent::draft_locks::schedule1_1601fq::LOCK.to_string());
    }
    if let Some(why) = rows_income_q::closed_refusal(kind, draft, key, value)
        .map(str::to_string)
        .or_else(|| rows_annual_individual::closed_refusal(kind, draft, key, value))
    {
        return Some(why);
    }
    if let Some((_, tag)) = rows_donor_estate::closed(kind, draft)
        .into_iter()
        .find(|(k, _)| k == key)
    {
        return Some(tag.to_string());
    }
    if rows_withholding::gated(kind, draft, key) == Some(true)
        || rows_monthly::gated(kind, draft, key) == Some(true)
    {
        return conditions::tag(code, key);
    }
    if let Some(tag) = rows_income_q::gated(kind, draft, key) {
        return Some(tag.to_string());
    }
    if rows_annual_individual::gated(kind, draft, key) {
        return conditions::tag(code, key);
    }
    let shown = Value::Object(
        agent::field_map(kind, draft)
            .unwrap_or_default()
            .into_iter()
            .map(|(k, v)| (k, Value::String(v)))
            .collect(),
    );
    if let Some(tag) = conditions::off_now(kind, draft, &shown, key) {
        return Some(tag);
    }
    if let Some(tag) = rows_as_needed::off(kind, draft, &shown)
        .get(key)
        .and_then(Value::as_str)
    {
        return Some(tag.to_string());
    }
    if let Some(tag) = rows_excise::off(kind, draft, &shown)
        .get(key)
        .and_then(Value::as_str)
    {
        return Some(tag.to_string());
    }
    None
}

/// Apply the page's edits to `draft` the one way both the draft fill and the
/// live print preview use, so the preview never prints a different answer
/// than the page shows. Returns the rejected keys with their reasons.
/// `unlocked`: profile boxes the page has open, opened with Edit or left
/// blank by the profile (a radio by its own key or its item's group box);
/// their edits stay on this return.
fn apply_screen_edits(
    kind: AgentFormKind,
    draft: &mut Value,
    edits: &Map<String, Value>,
    editable: bool,
    unlocked: &BTreeSet<String>,
) -> Result<Map<String, Value>, HostError> {
    // 1600PT/1600VT Part I fields an older draft lacks stay out while blank (P2-4).
    let absent_part_i = rows_monthly::absent_part_i(kind, draft);
    let rejected = apply_screen_edits_here(kind, draft, edits, editable, unlocked)?;
    rows_monthly::keep_absent_blank(&absent_part_i, draft);
    Ok(rejected)
}

fn apply_screen_edits_here(
    kind: AgentFormKind,
    draft: &mut Value,
    edits: &Map<String, Value>,
    editable: bool,
    unlocked: &BTreeSet<String>,
) -> Result<Map<String, Value>, HostError> {
    // An open radio opens its item's group box, and an open group box its radios.
    let def = kind.definition();
    let expand = |keys: &BTreeSet<String>| {
        let mut open: BTreeSet<String> = keys.clone();
        for entry in keys.iter().filter_map(|key| def.box_def(key)) {
            open.extend(entry.group.clone());
            open.extend(entry.members.iter().cloned());
        }
        open
    };
    let profile_open = expand(unlocked);
    let lift = |key: &str| {
        if profile_open.contains(key) {
            catalogs::Lift::Profile
        } else {
            catalogs::Lift::Nothing
        }
    };
    // A stored draft is brought to the current model first, so no write
    // below is undone by a migration in the compute (2551Q's manual
    // penalties).
    agent::prepare_for_writes(kind, draft).map_err(host_error)?;
    let mut rejected = Map::new();
    // The boxes this batch blanks (an excise return joins decision D8 only
    // when a whole penalty group is blanked, PR 11).
    let blanked: Vec<String> = edits
        .iter()
        .filter(|(_, v)| v.is_null() || v.as_str().is_some_and(|text| text.trim().is_empty()))
        .map(|(k, _)| k.clone())
        .collect();
    let mut edits: Vec<_> = edits.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    edits.sort_by_key(|(key, _)| catalogs::edit_order(kind, key));
    // 2551Q's penalty boxes come last, so they are judged on the batch's
    // own Item 13 answer (an 8% answer in the same batch refuses them).
    if kind == AgentFormKind::Form2551Q {
        let groups = penalties::groups(kind);
        edits.sort_by_key(|(key, _)| groups.iter().any(|group| group.keys.contains(key)));
    }
    // What each box was sent, for a gate that reads the write itself.
    let sent: BTreeMap<String, Value> = edits.iter().cloned().collect();
    let shown = values_json(kind, draft).map_err(host_error)?;
    let pools = combs::pools(kind.form_code());
    // Whether each penalty group was edited before this batch: an amount in
    // one box of a batch does not open the others, and blanking the group
    // from a partly edited state clears all of it. 0605's group is not
    // computed and is open: it is always "edited".
    let computes = penalties::computes(kind);
    let penalty_groups: Vec<(penalties::Group, bool)> = penalties::groups(kind)
        .into_iter()
        .map(|group| {
            let edited = !computes || penalties::edited(&group, draft);
            (group, edited)
        })
        .collect();
    // A one-date box's parts are judged whole, as the page reads a date
    // (PR 9's forms, rows_as_needed.rs).
    let date_refusals = rows_as_needed::refuse_dates(kind, &shown, &edits);
    for month in date_refusals.values() {
        rejected.insert(month.clone(), json!(rows_as_needed::DATE_ERROR));
    }
    // A period's month+year and a range's two ends are judged whole the
    // same way (PR 3): the month's box carries the period's sentence, the
    // To end's the range's.
    let period_refusals = rows_as_needed::refuse_periods(kind, &shown, &edits);
    for month in period_refusals.values() {
        rejected.insert(month.clone(), json!(rows_as_needed::PERIOD_ERROR));
    }
    let range_refusals = rows_as_needed::refuse_ranges(kind, &shown, &edits);
    for to in range_refusals.values() {
        rejected.insert(to.clone(), json!(rows_as_needed::RANGE_ERROR));
    }
    let batch_refusals: std::collections::BTreeMap<String, String> = date_refusals
        .into_iter()
        .chain(period_refusals)
        .chain(range_refusals)
        .collect();
    // 0605's split-date groups this batch touches (B1); judged and written
    // below, before the per-key loop.
    let split_groups = rows_as_needed::split_date_groups(kind, &shown, &edits);
    let mut planned = plan_choice_edits(kind, draft, &shown, edits);
    // 2551Q Item 16's gate is decided by Amended Return and Item 13. Judge
    // those controlling answers first when they are anywhere in the batch,
    // so `{txt16: "42", amendedRtn_1: "true"}` opens the box before the 42
    // is judged; the controls keep their own relative order.
    if kind == AgentFormKind::Form2551Q {
        planned.sort_by_key(|(key, _)| {
            !matches!(
                key.as_str(),
                "frm2551Qv2018:amendedRtn_1"
                    | "frm2551Qv2018:amendedRtn_2"
                    | "frm2551Qv2018:taxRate1"
                    | "frm2551Qv2018:taxRate2"
            )
        });
    }
    // When a batch touches a recompute-gated box, judge its controlling
    // choices first rather than trusting the key order a page replay sent.
    // Other writes keep their relative order: a gated entry can itself be
    // the condition that opens a later ordinary box (1701MS item 20 follows
    // the Schedule B1 amount), so moving every gated box to the end would
    // invert that dependency. A closing choice still makes the gated write
    // refuse, so no dormant value can slip through an atomic batch.
    let recompute_gated: std::collections::BTreeSet<&str> =
        bir_core::forms::agent::gated_rows::keys(kind)
            .into_iter()
            .collect();
    if planned
        .iter()
        .any(|(key, _)| recompute_gated.contains(key.as_str()))
    {
        let def = kind.definition();
        planned.sort_by_key(|(key, step)| {
            let sent_date = matches!(
                step,
                ChoiceStep::Fill(value)
                    if value.as_str().is_some_and(|text| {
                        let parts: Vec<&str> = text.split('/').collect();
                        parts.len() == 3
                            && parts[..2].iter().all(|part| part.len() == 2)
                            && parts[2].len() == 4
                            && parts.iter().all(|part| part.bytes().all(|b| b.is_ascii_digit()))
                    })
            );
            let opening_answer = matches!(
                def.bindings.get(key).map(|bound| &bound.binding),
                Some(bir_core::forms::agent::Binding::Choice { .. })
                    | Some(bir_core::forms::agent::Binding::Text { date: Some(_), .. })
            ) || (!recompute_gated.contains(key.as_str())
                && (matches!(step, ChoiceStep::Set(_) | ChoiceStep::Untick) || sent_date));
            usize::from(!opening_answer)
        });
    }
    // The draft paths this batch's picks write — a member's pick, a group
    // box's option, a filer-type step. The value a choice box was sent, as
    // its binding spells it ("true"/"false"/an option value).
    let sent_option = |value: &Value| -> String {
        value
            .as_str()
            .map(str::to_string)
            .or_else(|| value.as_bool().map(|b| b.to_string()))
            .unwrap_or_default()
    };
    let picked_paths: BTreeSet<String> = planned
        .iter()
        .flat_map(|(key, step)| match step {
            ChoiceStep::Fill(value) if !is_unticked(value) => {
                option_paths(def, key, &sent_option(value))
            }
            ChoiceStep::Set(sets) => sets.iter().map(|(path, _)| path.clone()).collect(),
            _ => Vec::new(),
        })
        .collect();
    // 0605's Items 4 and 7: three boxes, one nullable date per group (B1).
    // A batch touching a group is judged as one date and written whole —
    // an impossible complete date refuses every part it sent (the month's
    // box carries the sentence), a partial one lands its parts.
    let mut split_done: BTreeSet<String> = BTreeSet::new();
    for group in split_groups {
        let sent_keys: Vec<String> = group
            .keys
            .iter()
            .zip(group.sent.iter())
            .filter_map(|(key, sent)| sent.as_ref().map(|_| key.to_string()))
            .collect();
        split_done.extend(sent_keys.iter().cloned());
        if !editable {
            for key in &sent_keys {
                rejected.insert(key.clone(), json!("this return is no longer a draft"));
            }
            continue;
        }
        // Each sent part's own range; a bad part refuses only its box and
        // the draft's current part stands in for it.
        let mut parts = group.current;
        for (index, (key, sent)) in group.keys.iter().zip(group.sent.iter()).enumerate() {
            let Some(text) = sent else {
                continue;
            };
            if text.trim().is_empty() {
                parts[index] = None;
                continue;
            }
            match text.trim().parse::<u16>() {
                Ok(value) => {
                    let in_range = match index {
                        0 => (1..=12).contains(&value),
                        1 => (1..=31).contains(&value),
                        _ => (1000..=9999).contains(&value),
                    };
                    if in_range {
                        parts[index] = Some(value);
                    } else {
                        let what = ["month (01-12)", "day (01-31)", "four-digit year"][index];
                        rejected.insert(
                            key.to_string(),
                            json!(format!(
                                "`{key}` must be the {what} of a date (got `{text}`)"
                            )),
                        );
                    }
                }
                Err(_) => {
                    rejected.insert(
                        key.to_string(),
                        json!(format!("`{key}` must be a whole number (got `{text}`)")),
                    );
                }
            }
        }
        match agent::fill_0605_date_parts(kind, draft, group.which, parts) {
            Ok(()) => {
                for key in &sent_keys {
                    mark_trigger_date(kind, draft, key);
                }
            }
            Err(message) => {
                // The impossible complete date refuses the batch whole,
                // keyed to the month's box; the other sent parts were
                // already marked done above.
                rejected.insert(group.keys[0].to_string(), json!(message));
            }
        }
    }
    for (key, step) in planned {
        if split_done.contains(&key) {
            continue;
        }
        if batch_refusals.contains_key(&key) {
            continue;
        }
        if !editable {
            rejected.insert(key.clone(), json!("this return is no longer a draft"));
            continue;
        }
        // 1606 Items 21 to 26 are shut unless Item 20 is an installment
        // sale. Item 21 copies Item 28A's gross selling price, so even a
        // blank write into the shut copy is refused; blanks to the other
        // installment-only boxes remain clears.
        if kind.form_code() == "1606"
            && bir_core::forms::agent::draft_locks::installment_1606::KEYS.contains(&key.as_str())
            && let Some(value) = sent.get(&key)
            && (key == "frm1606:txtSelling"
                || (!value.is_null()
                    && value
                        .as_str()
                        .is_none_or(|text| !agent::carry::is_blank_value(text))))
            && let Some(reason) =
                bir_core::forms::agent::draft_locks::installment_1606::lock_reason(draft)
        {
            rejected.insert(key.clone(), json!(reason));
            continue;
        }
        // 2551Q's Item 13 on a later quarter whose filed Q1 is in this app
        // is that Q1's answer (`draft_locks::item_13`).
        if let Some(lock) = agent::draft_locks::item_13::lock(kind, draft, &key) {
            rejected.insert(key.clone(), Value::String(format!("`{key}`: {lock}")));
            continue;
        }
        // A box the page shows as the profile's (core-locked, or the filer's
        // own name matched by key) takes an edit only once opened: the host
        // keeps the lock it reports.
        if def
            .box_def(&key)
            .is_some_and(|entry| agent::is_profile_box(def, entry))
            && !profile_open.contains(&key)
        {
            let reason = bir_core::forms::agent::Lock::Profile.reason();
            rejected.insert(key.clone(), Value::String(format!("`{key}` {reason}")));
            continue;
        }
        // A radio written by direct draft steps keeps the locks a fill keeps:
        // the return's period and computed boxes stay as they are.
        if matches!(step, ChoiceStep::Set(_) | ChoiceStep::Untick)
            && let Some(reason) = set_refusal(def, &key)
        {
            rejected.insert(key.clone(), Value::String(reason));
            continue;
        }
        // A schedule/specification box whose own recompute clears its probe
        // is shut with the official condition, judged after this batch's
        // earlier answers. Blank writes stay clears.
        if let Some(value) = sent.get(&key)
            && !value.is_null()
            && value
                .as_str()
                .is_none_or(|text| !agent::carry::is_blank_value(text))
            && value.as_f64() != Some(0.0)
            && !is_unticked(value)
            && let Some(reason) = bir_core::forms::agent::gated_rows::lock_reason(kind, draft, &key)
        {
            rejected.insert(key.clone(), json!(reason));
            continue;
        }
        // 1701Q's spouse part while it is closed says what opens it, its
        // penalty boxes too (PR 5, rows_income_q.rs).
        if let ChoiceStep::Fill(value) = &step
            && let Some(why) = rows_income_q::closed_refusal(kind, draft, &key, value)
        {
            rejected.insert(key.clone(), json!(why));
            continue;
        }
        // The annual individual returns' spouse part while it is closed says
        // what opens it, for a radio or its group box alike, read on the
        // draft as this batch has left it (PR 7, rows_annual_individual.rs).
        if let Some(why) = sent
            .get(&key)
            .and_then(|value| rows_annual_individual::closed_refusal(kind, draft, &key, value))
        {
            rejected.insert(key.clone(), json!(why));
            continue;
        }
        // A "false" that writes a path this batch's picks write is a pick's
        // sibling noise — on some forms a member's "false" is another
        // answer (1701MS's Profession false is Mixed) — never the pick's
        // undo. Dropped as silently as the group siblings
        // plan_choice_edits drops (review F1). Only the sibling's own
        // "false" is noise: "" is a blank the refused-arm judges, and "0"
        // is a real option (1606's treaty list), neither a pick's undo.
        if let ChoiceStep::Fill(value) = &step
            && (value.as_str() == Some("false") || value.as_bool() == Some(false))
            && option_paths(def, &key, &sent_option(value))
                .iter()
                .any(|path| picked_paths.contains(path))
        {
            continue;
        }
        // A SHOWN_WIDER box the page showed ticked while the draft holds a
        // wider answer than its tick writes: the tick is a re-ask of the
        // shown answer, so it writes nothing unless the draft — as this
        // batch has left it — already holds the tick (review F3, judged
        // when the step runs as decision P4-18's unticks are).
        if let ChoiceStep::Fill(value) = &step
            && !is_unticked(value)
            && shown_wider(kind, &key)
            && shown.get(&key).and_then(Value::as_str) == Some("true")
            && !holds_tick(def, draft, &key)
        {
            continue;
        }
        // 2551Q Item 16 is shut unless Amended Return is Yes without the 8%
        // option. A blank is a clear and is never refused; zero is already
        // what the shut box holds, so it is a no-op rather than a refusal.
        if kind == AgentFormKind::Form2551Q
            && key == bir_core::forms::agent::draft_locks::item16_2551q::KEY
            && let Some(value) = sent.get(&key)
            && !value.is_null()
            && value
                .as_str()
                .is_none_or(|text| !agent::carry::is_blank_value(text))
            && value
                .as_str()
                .and_then(agent::parse_amount)
                .is_none_or(|amount| amount.abs() >= 0.005)
            && let Some(reason) =
                bir_core::forms::agent::draft_locks::item16_2551q::lock_reason(draft)
        {
            rejected.insert(key.clone(), json!(reason));
            continue;
        }
        // A previous-payment box is shut unless Amended Return is Yes; zero
        // is its already-empty state and passes as a no-op.
        if let Some(spec) = bir_core::forms::agent::draft_locks::previous_payment::spec(kind)
            && key == spec.key
            && let Some(value) = sent.get(&key)
            && !value.is_null()
            && value
                .as_str()
                .is_none_or(|text| !agent::carry::is_blank_value(text))
            && !bir_core::forms::agent::draft_locks::previous_payment::zero_write(value)
            && let Some(reason) =
                bir_core::forms::agent::draft_locks::previous_payment::lock_reason(spec, draft)
        {
            rejected.insert(key.clone(), json!(reason));
            continue;
        }
        // B16: a non-blank write to a box the corpus condition keeps shut is
        // refused with the box's own tag, judged on the draft as this batch
        // has made it so far (an opening answer earlier in the batch counts).
        // A blank or untick write is a clear and is never refused.
        if let Some(value) = sent.get(&key)
            && !value.is_null()
            && value
                .as_str()
                .is_none_or(|text| !agent::carry::is_blank_value(text))
            && !is_unticked(value)
            && let Some(tag) = conditions::off_now(kind, draft, &shown, &key)
        {
            rejected.insert(key.clone(), json!(tag));
            continue;
        }
        let mut next = draft.clone();
        // A computed penalty takes an amount only once its group is opened
        // with Edit (sent as unlocked) or already edited; a blank clears the
        // override, so the computed amount files again (rule 8).
        if let Some((group, edited)) = penalty_groups
            .iter()
            .find(|(group, _)| group.keys.contains(&key))
        {
            // 2551Q's Items 20-22 on an 8% return take no amount (the
            // official page zeroes and disables them): refused with the
            // reason, judged on the Item 13 answer this batch leaves, rather
            // than dropped by the compute. A blank only clears an amount an
            // older manual draft kept there.
            if penalties::eight_percent(kind, draft) {
                let blank = matches!(&step, ChoiceStep::Fill(value)
                    if value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty()));
                match penalties::kept_amount_path(kind, draft, &key) {
                    Some(path) if blank => {
                        set_draft_path(&mut next, &path, json!(0.0));
                        *draft = next;
                    }
                    Some(_) => {
                        rejected.insert(
                            key.clone(),
                            json!(format!("`{key}`: {}", penalties::KEPT_ON_EIGHT_PERCENT)),
                        );
                    }
                    None => {
                        rejected.insert(
                            key.clone(),
                            json!(format!("`{key}`: {}", penalties::EIGHT_PERCENT)),
                        );
                    }
                }
                continue;
            }
            // A group not on the return opens with nothing (PR 11's forms).
            if let ChoiceStep::Fill(value) = &step
                && let Some(lock) = rows_excise::closed_penalty(kind, draft, group, value)
            {
                rejected.insert(key.clone(), json!(format!("`{key}` is {lock}")));
                continue;
            }
            if !unlocked.contains(&key) && !edited {
                let lock = rows_income_q::penalty_lock(kind, draft, &key)
                    .or_else(|| rows_annual_individual::penalty_lock(kind, draft, &key))
                    .or_else(|| rows_excise::penalty_lock(kind, draft, &key))
                    .unwrap_or(penalties::LOCK);
                rejected.insert(key.clone(), json!(format!("`{key}` is {lock}")));
                continue;
            }
            if let (ChoiceStep::Fill(value), Some(path)) = (&step, penalties::path_of(kind, &key))
                && (value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty()))
            {
                set_draft_path(&mut next, &path, Value::Null);
                // "Use the computed amounts" on a 1701Q column still on its
                // typed amounts joins the model (PR 5).
                rows_income_q::join_model(kind, &mut next, &key);
                // "Use the computed amounts" on a 1701 column still on its
                // typed amounts joins the model (PR 7).
                rows_annual_individual::join_model(kind, &mut next, &key);
                *draft = next;
                continue;
            }
            // A 1701 column with no penalty state yet takes the amount as
            // its override (PR 7).
            rows_annual_individual::make_room(kind, &mut next, &key);
        }
        // A Part II date cleared on the page clears the draft's date (PR 6;
        // the whole-date binding takes only MM/DD/YYYY text).
        if let ChoiceStep::Fill(value) = &step
            && let Some(path) = rows_1604::cleared_date(kind, &key, value)
        {
            set_draft_path(&mut next, &path, Value::String(String::new()));
            *draft = next;
            continue;
        }
        // What the batch wrote, for PR 11's host refusals below. 2551Q's
        // money boxes normalize through the official cent rounding before the
        // write, as the official page does on blur.
        let written = match &step {
            ChoiceStep::Fill(value) => Some(form_2551q_amount_entry_value(kind, &key, value)),
            ChoiceStep::Set(_) | ChoiceStep::Untick => None,
        };
        let result = match step {
            // A pooled address (rule 5) comes as one text on its first line.
            ChoiceStep::Fill(value) if pools.contains_key(&key) => {
                combs::write_pool(kind, &pools[&key], &mut next, &value, |line: &str| {
                    lift(line)
                })
            }
            ChoiceStep::Fill(value) => {
                let numeric_date_clear = value.as_str().is_some_and(|s| s.trim().is_empty())
                    && rows_as_needed::clear_date_part_as_zero(kind.form_code(), &key)
                    && def
                        .bindings
                        .get(&key)
                        .is_some_and(|bound| matches!(bound.binding, Binding::Whole { .. }));
                let normalized = written.as_ref().expect("a fill step writes").clone();
                let value = if numeric_date_clear {
                    json!("0")
                } else {
                    normalized
                };
                catalogs::fill(kind, &mut next, &key, &value, lift(&key))
            }
            ChoiceStep::Set(sets) => {
                for (path, value) in sets {
                    set_draft_path(&mut next, &path, value);
                }
                Ok(())
            }
            ChoiceStep::Untick => {
                untick(kind, &mut next, &key);
                Ok(())
            }
        };
        // A box the form would clear (its answer does not hold) or past its
        // official length is refused with its reason (PR 11's forms, 2551Q).
        let result = result.and_then(|()| {
            written
                .and_then(|value| {
                    rows_excise::refusal(kind, &next, &key, &value)
                        .or_else(|| form_2551q_amount_refusal(kind, &key, &value))
                })
                .map_or(Ok(()), Err)
        });
        match result {
            Ok(()) => {
                // A profile box edited here keeps the edit when the profile
                // changes later (`follow_profile`).
                // A category pick on 0619E or 0619F is the filer's answer
                // for this return (B8), recorded the same way.
                if def
                    .box_def(&key)
                    .is_some_and(|entry| agent::is_profile_box(def, entry))
                    || fact_asks::answers_on_return(kind, &key)
                {
                    mark_profile_edit(&mut next, &key);
                }
                mark_trigger_date(kind, &mut next, &key);
                *draft = next;
            }
            Err(message) => {
                rejected.insert(key.clone(), Value::String(message));
            }
        }
    }
    // "Use the computed amounts" on an excise return stored before decision
    // maintainer decision (excise penalties run from the typed date) (PR 11),
    // or a 1800 or 1801 return stored before maintainer decision (1800/1801
    // penalties run from the due date),
    // puts it on the typed due date.
    let groups: Vec<penalties::Group> =
        penalty_groups.into_iter().map(|(group, _)| group).collect();
    rows_excise::join_if_group_blanked(kind, draft, &groups, &blanked, &rejected);
    Ok(rejected)
}

/// Whether a 2551Q key is one of the money boxes covered by the official
/// cent normalization and the amount-limit entry check.
fn is_2551q_amount_entry_key(key: &str) -> bool {
    matches!(
        key,
        "txtATCAmt1"
            | "txtATCAmt2"
            | "txtATCAmt3"
            | "txtATCAmt4"
            | "txtATCAmt5"
            | "txtATCAmt6"
            | "frm2551Qv2018:txt15"
            | "frm2551Qv2018:txt16"
            | "frm2551Qv2018:txt17"
            | "frm2551Qv2018:txt20"
            | "frm2551Qv2018:txt21"
            | "frm2551Qv2018:txt22"
    )
}

/// The value a 2551Q money box holds once the official page's blur formatting
/// has run: centavos, rounded half up. Non-numeric text is left to the box's
/// ordinary amount validation.
fn form_2551q_amount_entry_value(kind: AgentFormKind, key: &str, value: &Value) -> Value {
    if kind != AgentFormKind::Form2551Q || !is_2551q_amount_entry_key(key) {
        return value.clone();
    }
    let amount = match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let clean = s.trim().replace(',', "");
            if clean.is_empty() {
                return value.clone();
            }
            clean.parse::<f64>().ok()
        }
        _ => None,
    };
    amount
        .filter(|amount| amount.is_finite())
        .and_then(|amount| {
            serde_json::Number::from_f64(bir_core::forms::official_inputs::cents(amount))
        })
        .map(Value::Number)
        .unwrap_or_else(|| value.clone())
}

/// Refuse 2551Q amount edits at entry when they exceed the official 12-char
/// typed taxable-amount limit (`txtATCAmt1..6`) or the 12-digit peso comb
/// (`frm2551Qv2018:txt15..22`), so entry, Check, and Queue agree.
fn form_2551q_amount_refusal(kind: AgentFormKind, key: &str, value: &Value) -> Option<String> {
    if kind != AgentFormKind::Form2551Q {
        return None;
    }
    let amount = match value {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => {
            let clean = s.trim().replace(',', "");
            if clean.is_empty() {
                return None;
            }
            clean.parse::<f64>().ok()?
        }
        _ => return None,
    };
    if !amount.is_finite() {
        return None;
    }
    if matches!(
        key,
        "txtATCAmt1" | "txtATCAmt2" | "txtATCAmt3" | "txtATCAmt4" | "txtATCAmt5" | "txtATCAmt6"
    ) {
        if !bir_core::forms::form_2551q::fits_taxable_amount_input(amount.abs()) {
            return Some(bir_core::forms::form_2551q::taxable_amount_limit_message(
                None,
            ));
        }
        if amount < 0.0 {
            return Some("Must be zero or greater; enter a non-negative amount.".to_string());
        }
    } else if matches!(
        key,
        "frm2551Qv2018:txt15"
            | "frm2551Qv2018:txt16"
            | "frm2551Qv2018:txt17"
            | "frm2551Qv2018:txt20"
            | "frm2551Qv2018:txt21"
            | "frm2551Qv2018:txt22"
    ) {
        if !bir_core::forms::form_2551q::fits_decimal_comb(
            amount,
            bir_core::forms::form_2551q::FORM_2551Q_AMOUNT_INTEGER_CELLS,
        ) {
            return Some(bir_core::forms::form_2551q::amount_comb_limit_message(None));
        }
        if amount < 0.0 {
            return Some("Must be zero or greater; enter a non-negative amount.".to_string());
        }
    }
    None
}

/// Why a box's direct draft steps (`ChoiceStep::Set`) are refused: it is
/// computed, or it (or its item's group box) picks the return's identity.
fn set_refusal(def: &AgentFormDef, key: &str) -> Option<String> {
    let entry = def.box_def(key)?;
    if entry.computed || entry.required == "computed" {
        return Some(format!("`{key}` is computed by BIR's own formulas"));
    }
    let lock = def
        .bindings
        .get(key)
        .or_else(|| {
            entry
                .group
                .as_deref()
                .and_then(|group| def.bindings.get(group))
        })
        .and_then(|bound| bound.lock);
    (lock == Some(agent::Lock::Identity))
        .then(|| format!("`{key}` {}", agent::Lock::Identity.reason()))
}

/// One planned write of `screen_form_fill`.
enum ChoiceStep {
    /// The ordinary box fill.
    Fill(Value),
    /// Direct draft writes (JSON pointer -> value).
    Set(Vec<(String, Value)>),
    /// Untick the ticked member of a group of three or more ([`untick`]).
    Untick,
}

/// Whether `draft` holds what ticking `key` writes (its `"true"` option).
fn holds_tick(def: &AgentFormDef, draft: &Value, key: &str) -> bool {
    match def.bindings.get(key).map(|bound| &bound.binding) {
        Some(Binding::Choice { options }) => options
            .iter()
            .filter(|option| option.value == "true")
            .flat_map(|option| option.set.iter())
            .all(|(path, value)| draft.pointer(path) == Some(value)),
        _ => false,
    }
}

/// Decision P4-18: untick `key`, the ticked member of a group of three or
/// more, on the draft as the batch has left it when this step runs. A
/// member an earlier step of the batch already moved off (the group box
/// answered another way) is no longer ticked: nothing is written. Otherwise
/// each path its tick writes ends as [`untick_blanks`] says.
fn untick(kind: AgentFormKind, draft: &mut Value, key: &str) {
    let def = kind.definition();
    if !holds_tick(def, draft, key) {
        return;
    }
    for (path, write) in untick_blanks(kind, draft, &true_option_paths(def, key)) {
        if let UntickWrite::Blank(value) = write {
            set_draft_path(draft, &path, value);
        }
    }
}

fn is_unticked(value: &Value) -> bool {
    match value {
        Value::Bool(b) => !b,
        Value::Null => true,
        Value::String(s) => matches!(s.trim(), "" | "false" | "0" | "N"),
        _ => false,
    }
}

/// Paths a choice box's `value` option writes (`"false"` for a sibling
/// untick, `"true"` for its pick, the option values of a group box).
fn option_paths(def: &AgentFormDef, key: &str, value: &str) -> Vec<String> {
    match def.bindings.get(key).map(|bound| &bound.binding) {
        Some(Binding::Choice { options }) => options
            .iter()
            .filter(|option| option.value == value)
            .flat_map(|option| option.set.keys().cloned())
            .collect(),
        _ => Vec::new(),
    }
}

/// Paths a choice box's `"true"` option writes.
fn true_option_paths(def: &AgentFormDef, key: &str) -> Vec<String> {
    option_paths(def, key, "true")
}

/// The unanswered variants an answer-list field may have, tried in this
/// order once `null` does not parse (2000OT's ATC writes `Unanswered`).
pub(crate) const UNTICK_UNANSWERED: [&str; 4] = ["unanswered", "none", "Unanswered", "None"];

/// What unticking the ticked member of a group of three or more does at one
/// of its draft paths (decision P4-18).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum UntickWrite {
    /// Writes this value: `null` where the field is nullable (the item
    /// unanswered, as before), else the field's own unanswered variant
    /// ([`UNTICK_UNANSWERED`]) where it is an answer list that has one:
    /// PR 11's excise manner items, and the groups whose `null` failed the
    /// whole fill on 1601EQ, 1602Q, 1700, 1701, 1701A, 1701MS, 1702EX, 2000
    /// and 2000OT.
    Blank(Value),
    /// Keeps the answer: the field takes any text, so it is not an answer
    /// list and only `null` would blank it.
    KeptText,
    /// Keeps the answer: the field has no `null` and none of
    /// [`UNTICK_UNANSWERED`]. 2552 item 11 is the one case: its
    /// `Form2552Transaction::Unspecified` default is not one of those
    /// variants, the group box refuses a blank ("must be one of LSE,
    /// Primary, Secondary"), and PR 9 decided an untick keeps the answer.
    KeptNoBlank,
}

/// [`UntickWrite`] for each of `paths`, judged per path by writing the
/// candidate on a copy of `draft` (with the paths before it written) and
/// checking the copy still parses as the form's draft. A path that keeps
/// its answer never stops the other paths' writes, nor the rest of the
/// edit.
pub(crate) fn untick_blanks(
    kind: AgentFormKind,
    draft: &Value,
    paths: &[String],
) -> Vec<(String, UntickWrite)> {
    let parses = |candidate: &Value| agent::identity(kind, candidate).is_ok();
    let mut next = draft.clone();
    let mut writes = Vec::new();
    for path in paths {
        let fits = |value: &Value| {
            let mut copy = next.clone();
            set_draft_path(&mut copy, path, value.clone());
            parses(&copy)
        };
        let write = if fits(&Value::Null) {
            UntickWrite::Blank(Value::Null)
        } else if fits(&json!("\u{1}not an answer")) {
            UntickWrite::KeptText
        } else {
            UNTICK_UNANSWERED
                .iter()
                .map(|variant| json!(variant))
                .find(|variant| fits(variant))
                .map_or(UntickWrite::KeptNoBlank, UntickWrite::Blank)
        };
        if let UntickWrite::Blank(value) = &write {
            set_draft_path(&mut next, path, value.clone());
        }
        writes.push((path.clone(), write));
    }
    writes
}

/// 1701 Item 6 and Part IV Item 3: the filer type and its "also a
/// compensation earner" flag. Compensation Earner alone is its own filer
/// type (ATC II011); beside Single Proprietor or Professional it marks mixed
/// income, as the official form's TPFilerType does.
fn form_1701_type_paths(kind: AgentFormKind, key: &str) -> Option<(&'static str, &'static str)> {
    if kind.form_code() != "1701" {
        return None;
    }
    let tail = key.rsplit(':').next().unwrap_or(key);
    if tail.starts_with("rdoPg1I6TaxpayerType") {
        Some(("/taxpayer_type", "/taxpayer_also_compensation_earner"))
    } else if tail.starts_with("rdoPg2I3SpouseType") {
        Some(("/spouse/filer_type", "/spouse_also_compensation_earner"))
    } else {
        None
    }
}

/// The official radio name groups of an agent-form package (`name` ->
/// control ids), from each form's runtime-control inventory
/// (rules/forms/<package>/fixtures/runtime-control-inventory-v796.json),
/// generated into forms/radio-name-groups.json. `None` for a form the
/// rules corpus has no inventory for (1701MS, 1701Q).
fn official_radio_groups(package: &str) -> Option<&'static BTreeMap<String, Vec<String>>> {
    static GROUPS: OnceLock<BTreeMap<String, BTreeMap<String, Vec<String>>>> = OnceLock::new();
    GROUPS
        .get_or_init(|| {
            serde_json::from_str(include_str!("../../../forms/radio-name-groups.json"))
                .expect("forms/radio-name-groups.json is package -> name -> ids")
        })
        .get(package)
}

/// Boxes that answer an official radio name group they are not drawn in,
/// with evidence: `(form code, key, group name, evidence)`.
pub(crate) const JOINED_RADIO_GROUPS: &[(&str, &str, &str, &str)] = &[
    (
        "2200S",
        "frm2200S:chkPymntManner_3",
        "frm2200S:chkPymntManner",
        "item 17 Other Similar Schemes is the third answer of the manner of payment beside items 15 \
     and 16 (PR 11; decision P4-16: unticking the manner leaves it unanswered); the official \
     page draws it as a tick box of its own name (chkPymntMannerOther)",
    ),
    (
        "2551Q",
        "frm2551Qv2018:taxRateNA",
        "frm2551Qv2018:taxRate",
        "Item 13 Not applicable is the third answer beside Graduated and 8%. The official HTML \
     draws only taxRate1 and taxRate2; Not applicable is this app's explicit election \
     (Item13Election::NotApplicable) and is not an official upload key",
    ),
];

/// Boxes the page shows ticked for a wider answer than their binding's
/// tick writes: `(form, key)`. Only these — 1701's and 1701A's tax-rate
/// pairs — may have a tick dropped: Graduated shows for every graduated
/// ATC but its tick writes II013's (1701) and i_i012's (1701A), so a
/// re-pick of the shown answer is a re-ask, not a move. Everywhere else a
/// shown tick is exactly the binding's answer and its re-pick writes it
/// again (review F3: the rule used to swallow the tick of any grouped box
/// judged on the pre-batch draft).
const SHOWN_WIDER: &[(&str, &str)] = &[
    ("1701", "frm1701:rdoPg1I21TaxRateG"),
    ("1701", "frm1701:rdoPg1I21TaxRateP"),
    ("1701", "frm1701:rdoPg2I12TaxRateG"),
    ("1701", "frm1701:rdoPg2I12TaxRateP"),
    ("1701A", "frm1701A:optTaxRate_1"),
    ("1701A", "frm1701A:optTaxRate_2"),
    ("1701A", "frm1701A:optSpouseTaxRate_1"),
    ("1701A", "frm1701A:optSpouseTaxRate_2"),
];

fn shown_wider(kind: AgentFormKind, key: &str) -> bool {
    SHOWN_WIDER
        .iter()
        .any(|(form, pinned)| *form == kind.form_code() && *pinned == key)
}

/// Each one-answer box's (group id, member count).
///
/// Where the form's official runtime inventory names radio groups, those are
/// the groups: the official name group's boxes this app can fill (bound, or
/// written by the host), plus [`JOINED_RADIO_GROUPS`]. 1701's and 1701A's
/// tax-rate radios are then the two-member pairs they are officially, not
/// part of the ATC.
///
/// Every other box keeps the grouping the agent definition gives it: a
/// radio of a group box (`radio_group`), or radio boxes without a group box
/// that write one draft field (`path:<pointer>`, 1701MS's and 1701Q's
/// items), counting only the boxes no official group claims. A box the host
/// writes itself (`catalogs::host_writes`) joins no such field group: its
/// probed binding is not what its tick does (1700's Schedule 1 row 2 Spouse
/// box was bound to item 17's filing status).
fn one_answer_groups(kind: AgentFormKind) -> BTreeMap<String, (String, usize)> {
    let def = kind.definition();
    let derived = derived_groups(kind);
    let Some(official) = official_radio_groups(kind.package()) else {
        return derived;
    };
    let fillable = |key: &str| {
        def.box_def(key).is_some_and(BoxDef::is_user_box)
            && (def.bindings.contains_key(key) || catalogs::host_writes(kind, key))
    };
    let mut groups = BTreeMap::new();
    for (name, ids) in official {
        let mut members: Vec<&str> = ids
            .iter()
            .map(String::as_str)
            .filter(|key| fillable(key))
            .collect();
        members.extend(
            JOINED_RADIO_GROUPS
                .iter()
                .filter(|(form, key, group, _)| {
                    *form == kind.form_code() && group == name && fillable(key)
                })
                .map(|(_, key, ..)| *key),
        );
        if members.len() >= 2 {
            for key in &members {
                groups.insert(key.to_string(), (name.clone(), members.len()));
            }
        }
    }
    let mut rest: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (key, (group, _)) in derived {
        if !groups.contains_key(&key) {
            rest.entry(group).or_default().push(key);
        }
    }
    for (group, keys) in rest {
        if keys.len() >= 2 {
            for key in &keys {
                groups.insert(key.clone(), (group.clone(), keys.len()));
            }
        }
    }
    groups
}

/// The grouping the agent definition gives: a radio of a group box
/// (`radio_group`) is in that group; radio boxes without a group box (1701
/// Item 7's ATCs) form one group per draft field their tick writes
/// (`path:<pointer>`), when two or more write it, leaving out the boxes the
/// host writes itself.
fn derived_groups(kind: AgentFormKind) -> BTreeMap<String, (String, usize)> {
    let def = kind.definition();
    let implicit_path = |entry: &BoxDef| -> Option<String> {
        if entry.group.is_some()
            || !entry.kind.contains("radio")
            || catalogs::host_writes(kind, &entry.key)
        {
            return None;
        }
        let paths = true_option_paths(def, &entry.key);
        (paths.len() == 1).then(|| paths[0].clone())
    };
    let mut implicit: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for entry in &def.boxes {
        if let Some(path) = implicit_path(entry) {
            implicit.entry(path).or_default().push(entry.key.clone());
        }
    }
    let mut groups = BTreeMap::new();
    for entry in &def.boxes {
        if let Some(group) = entry
            .group
            .as_deref()
            .and_then(|g| def.box_def(g))
            .filter(|g| g.radio_group)
        {
            groups.insert(entry.key.clone(), (group.key.clone(), group.members.len()));
        } else if let Some(path) = implicit_path(entry) {
            let members = implicit.get(&path).map_or(0, Vec::len);
            if members >= 2 {
                groups.insert(entry.key.clone(), (format!("path:{path}"), members));
            }
        }
    }
    groups
}

/// Turn the page's checkbox edits into writes that keep a radio group to one
/// answer. The probe binds each member's `"false"` to some other answer
/// (unticking Single Proprietor wrote Professional), and a batch that ticks
/// one member and unticks the rest could end on an unticked member's
/// "other" answer. So:
/// - a group with a ticked member in the batch ignores its unticked members;
/// - unticking a member that is not ticked does nothing;
/// - a sibling "false" beside a batch's pick never overwrites the pick
///   (judged when the step runs, `apply_screen_edits`);
/// - ticking a [`SHOWN_WIDER`] box the page already shows ticked writes
///   nothing when its tick would write another answer than the draft, as the
///   batch has left it, holds: the box shows a wider answer than its binding
///   writes (1701's Graduated shows for every graduated ATC but its tick
///   writes II013), so a pair's re-pick must not move the answer — judged
///   when the step runs, in `apply_screen_edits`;
/// - unticking the ticked member of a group of three or more leaves the
///   item unanswered where its field can say so, and otherwise keeps the
///   answer (`untick_blanks`); a yes/no pair keeps its official flip.
///
/// Edits keep their dependency order otherwise.
fn plan_choice_edits(
    kind: AgentFormKind,
    draft: &Value,
    shown: &Value,
    edits: Vec<(String, Value)>,
) -> Vec<(String, ChoiceStep)> {
    let def = kind.definition();
    let groups = one_answer_groups(kind);
    // (group id, member count) of a one-answer box.
    let group_info = |key: &str| -> Option<(String, usize)> { groups.get(key).cloned() };
    let group_of = |key: &str| -> Option<&BoxDef> {
        let group = def.box_def(key)?.group.as_deref()?;
        def.box_def(group).filter(|entry| entry.radio_group)
    };
    let ticked_groups: BTreeSet<String> = edits
        .iter()
        .filter(|(_, value)| !is_unticked(value))
        .filter_map(|(key, _)| group_info(key).map(|g| g.0))
        .collect();
    let mut plain = Vec::new();
    for (key, value) in edits {
        let unticked = is_unticked(&value);
        // 1801 item 15D's four frequency ticks (PR 10): a lone untick of the
        // chosen one would be a direct draft step here (three members or
        // more), which skips the host's own write (it clears the Others
        // text and asks first: rows_donor_estate.rs). Every other untick
        // keeps the rule below: one of a group with a box ticked in the
        // batch, or of a box not shown ticked, writes nothing.
        if rows_donor_estate::is_frequency_tick(kind, &key) {
            let group_ticked = group_info(&key).is_some_and(|(g, _)| ticked_groups.contains(&g));
            let shown_on = shown.get(&key).and_then(Value::as_str) == Some("true");
            if unticked && (group_ticked || !shown_on) {
                continue;
            }
            plain.push((key, ChoiceStep::Fill(value)));
            continue;
        }
        if let Some((type_path, flag_path)) = form_1701_type_paths(kind, &key) {
            let current = draft
                .pointer(type_path)
                .and_then(Value::as_str)
                .unwrap_or("");
            let mixed = draft
                .pointer(flag_path)
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let business = matches!(current, "SingleProprietor" | "Professional");
            if key.ends_with('C') && group_of(&key).is_none() {
                let sets = match (unticked, business) {
                    (false, true) => vec![(flag_path.to_string(), json!(true))],
                    (false, false) => vec![
                        (type_path.to_string(), json!("CompensationEarner")),
                        (flag_path.to_string(), json!(false)),
                    ],
                    (true, _) if current == "CompensationEarner" => vec![
                        (type_path.to_string(), Value::Null),
                        (flag_path.to_string(), json!(false)),
                    ],
                    (true, _) => vec![(flag_path.to_string(), json!(false))],
                };
                plain.push((key, ChoiceStep::Set(sets)));
                continue;
            }
            if group_of(&key).is_some() {
                let shown_on = shown.get(&key).and_then(Value::as_str) == Some("true");
                if unticked {
                    if ticked_groups.contains(&group_of(&key).unwrap().key) || !shown_on {
                        continue;
                    }
                    // Unticking the business type of a mixed-income filer
                    // leaves Compensation Earner ticked.
                    let rest = if mixed && business {
                        json!("CompensationEarner")
                    } else {
                        Value::Null
                    };
                    plain.push((
                        key,
                        ChoiceStep::Set(vec![
                            (type_path.to_string(), rest),
                            (flag_path.to_string(), json!(false)),
                        ]),
                    ));
                } else {
                    let pure_comp = current == "CompensationEarner";
                    let mut sets: Vec<(String, Value)> = Vec::new();
                    let option = match def.bindings.get(&key).map(|b| &b.binding) {
                        Some(Binding::Choice { options }) => {
                            options.iter().find(|o| o.value == "true")
                        }
                        _ => None,
                    };
                    let picked = option
                        .and_then(|o| o.set.get(type_path))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let picked_business =
                        matches!(picked.as_str(), "SingleProprietor" | "Professional");
                    sets.push((type_path.to_string(), json!(picked)));
                    sets.push((
                        flag_path.to_string(),
                        json!(picked_business && (mixed || pure_comp)),
                    ));
                    plain.push((key, ChoiceStep::Set(sets)));
                }
                continue;
            }
        }
        match group_info(&key) {
            Some((group, members)) if unticked => {
                if ticked_groups.contains(&group)
                    || shown.get(&key).and_then(Value::as_str) != Some("true")
                {
                    continue;
                }
                // 2200S item 17 is a tick box of its own (PR 11): unticking
                // it writes its false option, not the group's blank.
                if rows_excise::untick_writes_its_option(kind, &key) {
                    plain.push((key, ChoiceStep::Fill(value)));
                    continue;
                }
                // Decision P4-18, judged when the step runs. A box with no
                // tick of its own to undo (0605's quarter, written by the
                // host) takes its "false" as the host writes it.
                if members >= 3 && !true_option_paths(def, &key).is_empty() {
                    plain.push((key, ChoiceStep::Untick));
                } else {
                    plain.push((key, ChoiceStep::Fill(value)));
                }
            }
            Some(_) => plain.push((key, ChoiceStep::Fill(value))),
            None => plain.push((key, ChoiceStep::Fill(value))),
        }
    }
    plain
}

fn screen_form_validate(
    arguments: &HostArguments,
) -> Result<impl Future<Output = HostResult> + Send + use<>, HostError> {
    let kind = kind_of(arguments.string(0)?)?;
    let mut draft = draft_argument(arguments, 1)?;
    let sample = take_sample_mark(&mut draft);
    let amendment = take_amendment_mark(&mut draft);
    // Read here, on the host's thread: the evaluation runs on its own.
    let (rows_checked, facts) = with_database(|db| {
        let facts = if sample.is_some() {
            None
        } else {
            fact_asks::context_of(db, kind, &draft)
        };
        Ok((rows_1604::checked_rows(db, kind, &draft), facts))
    })?;
    Ok(async move {
        let checked = on_large_stack(move || -> Result<Value, String> {
            let mut draft = draft;
            let (mut values, mut errors, status) = evaluate_here(kind, &mut draft, &rows_checked)?;
            if let Some(mark) = &sample {
                blank_sample(&mark.blank, &mut values, &mut errors);
            }
            // A fact not set that changes what this return files: a message
            // on the row its card or box is on (decision 3); a boxed fact's
            // own sentence replaces the form's for the same box (B5/B7).
            let fact_errors = match &facts {
                Some(facts) if status == FilingStatus::Draft => {
                    let fields = fact_asks::error_fields(&errors);
                    let checks = fact_asks::checks(kind, facts, &draft, &values, &fields);
                    fact_asks::covered_errors(&mut errors, &checks);
                    fact_asks::block_errors(&checks)
                }
                _ => json!([]),
            };
            let options = catalogs::options(kind, &draft);
            let off = if status == FilingStatus::Draft {
                conditions::off_boxes(kind, &draft, &values)
            } else {
                Map::new()
            };
            let blank = sample.as_ref().map(|mark| mark.blank.clone());
            let penalty_groups = penalties::json(kind, &draft);
            let pool_texts = combs::pool_texts(kind, &draft);
            put_sample_mark(&mut draft, sample.as_ref());
            put_amendment_mark(&mut draft, amendment);
            Ok(json!({
                "draft": draft,
                "values": values,
                "options": options,
                "errors": errors,
                "fact_errors": fact_errors,
                "off": off,
                "penalties": penalty_groups,
                "pools": pool_texts,
                "blank": blank,
            }))
        })
        .and_then(|result| result)
        .map_err(host_error)?;
        Ok(json(checked))
    })
}

fn pending_notice_values(
    db: &Database,
    draft_id: i64,
) -> Result<BTreeMap<String, String>, bir_core::db::DbError> {
    Ok(db
        .settings_with_prefix("notice_pending:")?
        .into_iter()
        .filter(|(key, _)| {
            bir_core::forms::agent::draft_locks::pending_notices::parse_pending_key(key)
                .is_some_and(|(_, id)| id == draft_id)
        })
        .collect())
}

pub(crate) fn pending_notices_before_save(
    db: &Database,
    draft: &Value,
) -> Option<BTreeMap<String, String>> {
    let Some(id) = draft["id"].as_i64() else {
        return Some(BTreeMap::new());
    };
    match pending_notice_values(db, id) {
        Ok(values) => Some(values),
        Err(error) => {
            tracing::warn!("reading gate notices before the page save failed: {error}");
            None
        }
    }
}

/// The page already showed a clearing inline in the fill whose save created
/// it. Record exactly those new clearing events seen; a pending notice left
/// by the assistant or by another page remains pending. Deleting the pending
/// row after the seen write is cleanup: if cleanup fails the seen key still
/// keeps it off later openings.
pub(crate) fn mark_inline_clearances_seen(
    db: &Database,
    draft_id: i64,
    before: Option<BTreeMap<String, String>>,
    reported: &BTreeSet<String>,
) {
    let Some(before) = before else {
        return;
    };
    let after = match pending_notice_values(db, draft_id) {
        Ok(after) => after,
        Err(error) => {
            tracing::warn!("reading gate notices after the page save failed: {error}");
            return;
        }
    };
    for (key, value) in after {
        if before.get(&key) == Some(&value) {
            continue;
        }
        let Some((gate, id)) =
            bir_core::forms::agent::draft_locks::pending_notices::parse_pending_key(&key)
        else {
            continue;
        };
        if !reported.contains(&gate) {
            continue;
        }
        let event = serde_json::from_str::<Value>(&value)
            .ok()
            .and_then(|value| value["event"].as_str().map(str::to_string));
        let Some(event) = event else {
            tracing::warn!("{key}: pending gate notice has no event");
            continue;
        };
        let seen =
            bir_core::forms::agent::draft_locks::pending_notices::seen_key_for(&gate, id, &event);
        match db.insert_setting_if_absent(&seen, "1") {
            Ok(_) => {
                if let Err(error) = db.delete_setting(&key) {
                    tracing::warn!(
                        "removing the page-shown pending gate notice {key} failed: {error}"
                    );
                }
            }
            Err(error) => tracing::warn!("marking inline gate notice {key} seen failed: {error}"),
        }
    }
}

fn screen_form_save(arguments: &HostArguments) -> HostResult {
    let kind = kind_of(arguments.string(0)?)?;
    let mut draft = draft_argument(arguments, 1)?;
    if let Some(mark) = take_sample_mark(&mut draft) {
        return save_sample(kind, draft, &mark);
    }
    let expected = match arguments.get(2).map(to_json) {
        None | Some(Value::Null) => None,
        Some(expected) if expected.is_object() => Some(expected),
        Some(_) => return Err(host_error("expected must be a draft or null")),
    };
    let clearance_report_id = clearance_report_id(&draft);
    let amendment = take_amendment_mark(&mut draft);
    let inline_clearances = reported_inline_clearances(clearance_report_id);
    let id = with_database(|db| {
        if amendment.is_none()
            && let Some(expected) = expected.as_ref()
        {
            let Some(stored) = stored_return(db, kind, &draft).map_err(host_error)? else {
                return Err(host_error(
                    "changed since Continue: the return is no longer stored",
                ));
            };
            let stored_values = values_json(kind, &stored).map_err(host_error)?;
            let expected_values = values_json(kind, expected).map_err(host_error)?;
            if stored_values != expected_values {
                return Err(host_error(
                    "changed since Continue: stored field values differ",
                ));
            }
        }
        // 1600PT/1600VT: a Part I key the stored return lacks stays out while
        // blank, whatever the page sent (P2-4; the fill does the same,
        // rows_monthly::keep_absent_blank). An amendment's stored return is
        // the filed original it amends, until its first save.
        if rows_monthly::keeps_part_i(kind)
            && let Some(stored) = stored_return(db, kind, &draft).map_err(host_error)?
        {
            rows_monthly::keep_absent_blank(
                &rows_monthly::absent_part_i(kind, &stored),
                &mut draft,
            );
        }
        match &amendment {
            Some(mark) => {
                settle_trigger_flag(db, kind, &mut draft).map_err(host_error)?;
                reapply_penalty_context(db, kind, &mut draft).map_err(host_error)?;
                let before_notices = pending_notices_before_save(db, &draft);
                let saved = save_amendment(db, kind, &mut draft, mark, inline_clearances.clone())
                    .map_err(host_error);
                if let Ok(id) = saved {
                    mark_inline_clearances_seen(db, id, before_notices, &inline_clearances);
                    clear_inline_clearances(id);
                }
                saved
            }
            None => {
                settle_trigger_flag(db, kind, &mut draft).map_err(host_error)?;
                reapply_penalty_context(db, kind, &mut draft).map_err(host_error)?;
                refuse_replacing_a_stored_return(db, kind, &draft).map_err(host_error)?;
                let before_notices = pending_notices_before_save(db, &draft);
                let incoming = draft.clone();
                let saved = agent::save_draft_with_clearance_context(
                    kind,
                    db,
                    &mut draft,
                    incoming,
                    inline_clearances.clone(),
                )
                .map_err(host_error);
                if let Ok(id) = saved {
                    mark_inline_clearances_seen(db, id, before_notices, &inline_clearances);
                    clear_inline_clearances(id);
                }
                saved
            }
        }
    })?;
    let status = agent::identity(kind, &draft).map_err(host_error)?.status;
    Ok(json(json!({
        "id": id,
        "status": status_name(&status),
        "stored_period": stored_period(kind, &draft),
        "draft": draft,
    })))
}

/// Save a Form library sample (decided 2026-10-17): once its period is set
/// it becomes that period's return, with everything typed into it. The
/// matching rules come first: when the period already has a stored return
/// nothing is saved and the answer is `{saved: false, existing, opens}`, the
/// offer the page shows; a sample never replaces a stored return (the save
/// guard stays). An entry-numbered form, which never matches, takes the
/// year's next free entry. Saved: `{saved: true, id, status,
/// stored_period, draft}`, the draft no longer a sample.
fn save_sample(kind: AgentFormKind, mut draft: Value, mark: &SampleMark) -> HostResult {
    let code = kind.form_code();
    if !mark.set {
        return Err(host_error(format!(
            "set this {code} sample's period first: Save makes it the return for that period"
        )));
    }
    with_database(|db| {
        let numbered = NUMBERED_FORMS.contains(&code);
        let stored = if numbered {
            stored_for_date(db, kind, &draft).map_err(host_error)?
        } else {
            stored_for_period(db, kind, &draft).map_err(host_error)?
        };
        if let Some(stored) = stored {
            return Ok(json(json!({
                "saved": false,
                "existing": existing_return(db, kind, &stored).map_err(host_error)?,
                "opens": opens_for(kind, &stored).map_err(host_error)?,
            })));
        }
        if numbered {
            next_free_entry(db, kind, &mut draft).map_err(host_error)?;
        }
        refuse_replacing_a_stored_return(db, kind, &draft).map_err(host_error)?;
        settle_trigger_flag(db, kind, &mut draft).map_err(host_error)?;
        reapply_penalty_context(db, kind, &mut draft).map_err(host_error)?;
        let id = agent::save_draft(kind, db, &mut draft).map_err(host_error)?;
        let status = agent::identity(kind, &draft).map_err(host_error)?.status;
        Ok(json(json!({
            "saved": true,
            "id": id,
            "status": status_name(&status),
            "stored_period": stored_period(kind, &draft),
            "opens": opens_for(kind, &draft).map_err(host_error)?,
            "draft": draft,
        })))
    })
}

/// What `screen_form_open` takes to open exactly this stored return: its
/// year, the page period, and its stored key. An entry-numbered form's
/// key is its entry (the page period too); any other open-ended key of
/// 101 or more is a transaction's `MMDD`, whose page period is the month.
fn opens_for(kind: AgentFormKind, stored: &Value) -> Result<Value, String> {
    let identity = agent::identity(kind, stored)?;
    let numbered = NUMBERED_FORMS.contains(&kind.form_code());
    let period = match identity.period {
        FilingPeriod::Monthly(month) => u32::from(month),
        FilingPeriod::Quarterly(quarter) => u32::from(quarter),
        FilingPeriod::Annual => 0,
        FilingPeriod::OpenEnded(key) if key >= 101 && !numbered => key / 100,
        FilingPeriod::OpenEnded(key) => key,
    };
    Ok(json!({
        "year": identity.taxable_year,
        "period": period,
        "key": stored_period(kind, stored),
    }))
}

/// The stored return of an entry-numbered form (1606, 1706, 1707, 1707A,
/// 1800, 1801) for exactly the transaction date its draft's period parts
/// hold: the same taxpayer, year and date. `None` without a typed day
/// (0605), or when no entry of the year has that date: a new transaction.
fn stored_for_date(
    db: &Database,
    kind: AgentFormKind,
    draft: &Value,
) -> Result<Option<Value>, String> {
    let code = kind.form_code();
    let parts = sample_period_parts(kind);
    let typed_of = |draft: &Value| -> Result<TypedPeriod, String> {
        let values = values_json(kind, draft)?;
        let values = values.as_object().cloned().unwrap_or_default();
        Ok(read_typed_period(code, &parts, &values))
    };
    let typed = typed_of(draft)?;
    if typed.day.is_none() {
        return Ok(None);
    }
    let identity = agent::identity(kind, draft)?;
    let AgentFormKind::Queueable(queueable) = kind else {
        return Ok(None);
    };
    // Every stored entry of the year, read once, matched in memory: an
    // entry past MAX_ENTRY (stored by another writer) counts too, so a
    // same-date return is never stored twice.
    let rows: Vec<(i64, Value)> = bir_core::with_queueable_kind!(queueable, F => out_of_line(|| {
        db.list_queueable_drafts::<F>(&identity.tin, identity.taxable_year)
            .map_err(|error| read_error(code, error))?
            .into_iter()
            .map(|(entry, row)| {
                serde_json::to_value(row)
                    .map(|row| (entry, row))
                    .map_err(|error| error.to_string())
            })
            .collect::<Result<Vec<_>, String>>()
    })?);
    for (entry, row) in rows {
        if typed_of(&row)? != typed {
            continue;
        }
        if entry > i64::from(MAX_ENTRY) {
            return Err(format!(
                "a {code} return for this date is already stored as entry {entry}, past entry {MAX_ENTRY}, which this app cannot open; it is not stored again"
            ));
        }
        return Ok(Some(row));
    }
    Ok(None)
}

/// The highest entry number a new entry takes: a page period (`u8`), so
/// every entry opens with its own number. Stored entries past it are still
/// matched by date (`stored_for_date`), never stored again.
const MAX_ENTRY: u32 = 255;

/// Where an entry-numbered draft keeps its entry number.
fn entry_pointer(draft: &Value) -> &'static str {
    if draft.pointer("/open_ended_key").is_some() {
        "/open_ended_key"
    } else {
        // 0605 keeps its entry number in `month`.
        "/month"
    }
}

/// An entry-numbered form's sample (0605, 1606, 1706, 1707, 1707A, 1800,
/// 1801) that matched no stored transaction takes the first entry of its
/// year with no stored return.
fn next_free_entry(db: &Database, kind: AgentFormKind, draft: &mut Value) -> Result<(), String> {
    let code = kind.form_code();
    let pointer = entry_pointer(draft);
    for entry in 1..=MAX_ENTRY {
        let mut candidate = draft.clone();
        set_draft_path(&mut candidate, pointer, json!(entry));
        let identity = agent::identity(kind, &candidate)?;
        if identity.period != FilingPeriod::OpenEnded(entry) {
            return Err(format!("{code}: no entry number to save the sample under"));
        }
        if stored_return(db, kind, &candidate)?.is_none() {
            *draft = candidate;
            return Ok(());
        }
    }
    Err(format!("{code}: every entry number of the year is taken"))
}

/// When the draft was first made (`created_at`, top level or in its
/// lifecycle).
fn created_at(draft: &Value) -> Option<&str> {
    draft["created_at"]
        .as_str()
        .or_else(|| draft["lifecycle"]["created_at"].as_str())
}

/// The stored return for a draft's TIN, form, year and period, if any.
fn stored_return(
    db: &Database,
    kind: AgentFormKind,
    draft: &Value,
) -> Result<Option<Value>, String> {
    use bir_core::forms::*;
    let identity = agent::identity(kind, draft)?;
    let (tin, year) = (identity.tin.as_str(), identity.taxable_year);
    let column = bir_core::forms::queueable::period_column(&identity.period);
    let slot = u8::try_from(column).unwrap_or(0);
    fn to_value<T: serde::Serialize>(draft: Option<T>) -> Result<Option<Value>, String> {
        draft
            .map(|draft| serde_json::to_value(draft).map_err(|error| error.to_string()))
            .transpose()
    }
    match kind {
        AgentFormKind::Form1601C => out_of_line(|| {
            to_value(
                db.get_1601c_draft(tin, year, slot)
                    .map_err(|error| read_error("1601C", error))?,
            )
        }),
        AgentFormKind::Form2551Q => out_of_line(|| {
            to_value(
                db.get_2551q_draft(tin, year, slot)
                    .map_err(|error| read_error("2551Q", error))?,
            )
        }),
        AgentFormKind::Queueable(QueueableKind::Form2550Q) => out_of_line(|| {
            to_value(
                db.get_form_draft::<form_2550q::Form2550QDraft>(tin, "2550Q", year, Some(slot))
                    .map_err(|error| read_error("2550Q", error))?,
            )
        }),
        AgentFormKind::Queueable(queueable) => {
            bir_core::with_queueable_kind!(queueable, F => out_of_line(|| {
                let found = match stored::<F>(Some(db), tin, year, column)? {
                    Some(found) => Some(found),
                    None => db
                        .get_form_draft_v2::<F>(tin, F::FORM_CODE, year, &identity.period)
                        .map_err(|error| read_error(F::FORM_CODE, error))?,
                };
                to_value(found)
            }))
        }
    }
}

/// The stored return a sample's completed period matches: the return of the
/// same period (monthly: month and year; quarterly: quarter and year;
/// annual: year; per transaction: its date). How often the form is filed
/// is the screen index's (`freq`): a monthly form whose rows are keyed by
/// date (`MMDD`: 2200AN, 2200C, 2200S) matches any day of the month, the
/// day does not matter; an "As needed" form keyed by its transaction date
/// (2000OT, 2552) matches only that exact date, so a second transaction in
/// the same month is a return of its own.
fn stored_for_period(
    db: &Database,
    kind: AgentFormKind,
    draft: &Value,
) -> Result<Option<Value>, String> {
    let identity = agent::identity(kind, draft)?;
    let monthly =
        schema_entry(kind.form_code()).and_then(|form| form["freq"].as_str()) == Some("Monthly");
    match (kind, identity.period) {
        (AgentFormKind::Queueable(queueable), FilingPeriod::OpenEnded(key))
            if monthly && key >= 101 =>
        {
            let month = i64::from(key / 100);
            bir_core::with_queueable_kind!(queueable, F => out_of_line(|| {
                let found = latest::<F>(
                    Some(db),
                    &identity.tin,
                    identity.taxable_year,
                    mmdd_keys(month..=month, 0..=31),
                    |_| true,
                )?;
                found
                    .map(|found| serde_json::to_value(found).map_err(|error| error.to_string()))
                    .transpose()
            }))
        }
        _ => stored_return(db, kind, draft),
    }
}

/// What a save may write. A draft saves over the stored return of its TIN,
/// form, year and period only when that row is still a Draft and is this
/// very draft: the same row id; for 2550Q, whose rows keep no id, the same
/// `created_at`. A draft with an id saves only to that row. A filed or
/// queued return never changes here (an amendment does, through its own
/// save).
fn refuse_replacing_a_stored_return(
    db: &Database,
    kind: AgentFormKind,
    draft: &Value,
) -> Result<(), String> {
    let code = kind.form_code();
    let id = draft["id"].as_i64();
    let Some(stored) = stored_return(db, kind, draft)? else {
        return match id {
            Some(id) => Err(format!(
                "this {code} draft names row {id}, which is not stored for its period; open the return again"
            )),
            None => Ok(()),
        };
    };
    let status = agent::identity(kind, &stored)?.status;
    if status != FilingStatus::Draft {
        return Err(format!(
            "the {code} return for this period is {}; it can no longer change here (amend it instead)",
            status_name(&status)
        ));
    }
    let same_2550q = kind == AgentFormKind::Queueable(QueueableKind::Form2550Q)
        && created_at(&stored).is_some()
        && created_at(&stored) == created_at(draft);
    match (id, stored["id"].as_i64()) {
        (Some(id), Some(row)) if id == row => Ok(()),
        (Some(id), Some(row)) => Err(format!(
            "this {code} draft names row {id}, but its period is stored as row {row}; open the return again"
        )),
        (_, None) if same_2550q => Ok(()),
        _ => Err(format!(
            "a {code} return for this period is already stored; open it from the taxpayer's returns to change it"
        )),
    }
}

fn filing_status_named(name: &str) -> Option<FilingStatus> {
    Some(match name {
        "Draft" => FilingStatus::Draft,
        "Queued" => FilingStatus::Queued,
        "Submitted" => FilingStatus::Submitted,
        "Confirmed" => FilingStatus::Confirmed,
        "Paid" => FilingStatus::Paid,
        _ => return None,
    })
}

/// An amendment's first save: in one transaction, the user's revert of the
/// filed return (kept byte for byte as its amendment snapshot) and this
/// draft written in its row. Refused, with nothing changed, if the filed row
/// is no longer the one the amendment was copied from (the mark's status and
/// `updated_at`).
fn save_amendment(
    db: &Database,
    kind: AgentFormKind,
    draft: &mut Value,
    mark: &Value,
    reported: BTreeSet<String>,
) -> Result<i64, String> {
    use bir_core::db::AmendmentBase;
    let base = AmendmentBase {
        status: mark["status"]
            .as_str()
            .and_then(filing_status_named)
            .ok_or("this amendment does not say which filed return it amends; amend it again")?,
        updated_at: mark["updated_at"].as_str().unwrap_or("").to_string(),
    };
    // N3 trade-off on this first save: the only pre-image is the filed
    // original. If it still holds a gated value, the pending-notice layer
    // treats the recompute as the clearer even when the filer had already
    // blanked that open box before closing the gate; the copying amendment
    // has no separate pre-edit draft with which to tell those apart.
    let incoming = mark["id"]
        .as_i64()
        .and_then(|id| db.draft_summary_and_json(id).ok().flatten())
        .and_then(|(_, data_json)| serde_json::from_str::<Value>(&data_json).ok())
        .unwrap_or_else(|| draft.clone());
    agent::compute(kind, draft)?;
    let after = draft.clone();
    let writer = move || {
        bir_core::forms::agent::pending_settings_writer(
            kind,
            incoming.clone(),
            after.clone(),
            reported.clone(),
        )
    };
    let error = |error: bir_core::db::DbError| error.to_string();
    let draft_ref = &*draft;
    let id = match kind {
        AgentFormKind::Form1601C => out_of_line(|| {
            db.save_1601c_amendment_with_settings(
                &serde_json::from_value(draft_ref.clone()).map_err(|e| e.to_string())?,
                &base,
                writer(),
            )
            .map_err(error)
        })?,
        AgentFormKind::Form2551Q => out_of_line(|| {
            db.save_2551q_amendment_with_settings(
                &serde_json::from_value(draft_ref.clone()).map_err(|e| e.to_string())?,
                &base,
                writer(),
            )
            .map_err(error)
        })?,
        AgentFormKind::Queueable(queueable) => {
            bir_core::with_queueable_kind!(queueable, F => out_of_line(|| {
            let typed: F = serde_json::from_value(draft_ref.clone()).map_err(|e| e.to_string())?;
            db.save_queueable_amendment_with_settings(&typed, &base, writer()).map_err(error)
        })?)
        }
    };
    draft["id"] = Value::from(id);
    Ok(id)
}

/// Marks a new amended return (`screen_form_amend`) until its first save:
/// the filed return it amends, as it was (`status`, `updated_at`).
const AMENDMENT_MARK: &str = "screen_form_amendment";

fn take_amendment_mark(draft: &mut Value) -> Option<Value> {
    match draft {
        Value::Object(object) => object.remove(AMENDMENT_MARK).filter(|mark| !mark.is_null()),
        _ => None,
    }
}

fn put_amendment_mark(draft: &mut Value, mark: Option<Value>) {
    if let (Some(mark), Value::Object(object)) = (mark, draft) {
        object.insert(AMENDMENT_MARK.into(), mark);
    }
}

/// Open a NEW amended return for a stored return that reached BIR, copied
/// from it (`agent::amended_copy`). Nothing is stored and the filed return
/// is not touched until the amendment is first saved.
fn screen_form_amend(
    arguments: &HostArguments,
) -> Result<impl Future<Output = HostResult> + Send + use<>, HostError> {
    let tin: String = arguments
        .string(0)?
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let kind = kind_of(arguments.string(1)?)?;
    let code = kind.form_code();
    let year =
        u16::try_from(arguments.integer(2)?).map_err(|_| host_error("year is out of range"))?;
    let period = page_period(code, arguments.integer(3)?).map_err(host_error)?;
    let exact = arguments.get(4).and_then(|key| to_json(key).as_i64());
    let (amended, from_profile, status, updated_at, filed_id, carried) = with_database(|db| {
        let profile = db
            .get_profile_for_year(&tin, year)
            .map_err(|error| host_error(error.to_string()))?
            .ok_or_else(|| host_error(format!("no taxpayer profile with TIN {tin}")))?;
        let filed =
            load_draft(db, kind, &profile, year, period, false, exact).map_err(host_error)?;
        let filed_id = filed["id"].clone();
        if lifecycle_flag(&filed, "submitted_dry_run") {
            return Err(host_error("a test send is not filed and cannot be amended"));
        }
        let filed_identity = agent::identity(kind, &filed).map_err(host_error)?;
        let status = filed_identity.status;
        let updated_at = filed["updated_at"]
            .as_str()
            .or_else(|| filed["lifecycle"]["updated_at"].as_str())
            .unwrap_or("")
            .to_string();
        let mut amended = agent::amended_copy(kind, &filed).map_err(host_error)?;
        // The filing generation is the app's own fact: opening a real filed
        // return for amendment advances it past the filed generations kept in
        // amendment_snapshots. The editable "Amended Return?" answer never
        // decides identity across imports.
        let generation = db
            .list_amendment_snapshots(code, &tin, year, &filed_identity.period.to_period_key())
            .map(|snapshots| snapshots.len() as u64 + 2)
            .unwrap_or(2);
        amended["filing_generation"] = json!(generation);
        // A dormant amount on the filed original stays shut there; it does
        // not revive when the amendment answers Amended Yes. The amendment's
        // save announces this clearing through the pending gate notice.
        bir_core::forms::agent::draft_locks::previous_payment::clear_dormant_amendment_copy(
            kind,
            &filed,
            &mut amended,
        );
        // An amendment corrects its filed return: it is no carry.
        carry_forward::forget(&mut amended);
        // The amendment carries its filed return's typed parts, as opening
        // a stored return does, whether or not the filed return was opened
        // in this process.
        seed_amendment_parts(kind, &filed, &mut amended);
        let from_profile =
            load_draft(db, kind, &profile, year, period, true, None).map_err(host_error)?;
        let carried = carry_forward::open_fields(db, kind, &tin, &amended);
        Ok((amended, from_profile, status, updated_at, filed_id, carried))
    })?;
    Ok(async move {
        let mut opened = on_large_stack(move || {
            opened_json(
                kind,
                year,
                period,
                amended,
                from_profile,
                None,
                BTreeSet::new(),
            )
        })
        .and_then(|result| result)
        .map_err(host_error)?;
        put_amendment_mark(
            &mut opened["draft"],
            Some(json!({
                "status": status_name(&status),
                "updated_at": updated_at,
                "id": filed_id,
            })),
        );
        opened["amends"] = json!(status_name(&status));
        for (field, value) in carried {
            opened[field] = value;
        }
        Ok(json(opened))
    })
}

/// The filed version an amended return keeps in its history (its newest
/// amendment snapshot): its id, status and when it was filed. Null for a
/// return that was never amended.
fn filed_original(db: &Database, kind: AgentFormKind, draft: &Value) -> Result<Value, String> {
    let identity = agent::identity(kind, draft)?;
    let snapshots = db
        .list_amendment_snapshots(
            kind.form_code(),
            &identity.tin,
            identity.taxable_year,
            &identity.period.to_period_key(),
        )
        .map_err(|error| error.to_string())?;
    Ok(match snapshots.last() {
        Some(snapshot) => json!({
            "id": snapshot.id,
            "status": snapshot.status_at_revert,
            "filed_on": snapshot.confirmed_at.clone().or_else(|| snapshot.submitted_at.clone()),
        }),
        None => Value::Null,
    })
}

/// "View the filed original": an amended return's filed version, read-only,
/// from its history (the amendment snapshot, exactly as it was stored).
fn screen_form_filed_original(
    arguments: &HostArguments,
) -> Result<impl Future<Output = HostResult> + Send + use<>, HostError> {
    let kind = kind_of(arguments.string(0)?)?;
    let id = arguments.integer(1)?;
    let (draft, snapshot) = with_database(|db| {
        let snapshot = db
            .get_amendment_snapshot(id)
            .map_err(|error| host_error(error.to_string()))?
            .filter(|snapshot| snapshot.form_code == kind.form_code())
            .ok_or_else(|| host_error(format!("no filed {} original #{id}", kind.form_code())))?;
        let draft: Value = serde_json::from_str(&snapshot.draft_json)
            .map_err(|error| host_error(error.to_string()))?;
        Ok((draft, snapshot))
    })?;
    let identity = agent::identity(kind, &draft).map_err(host_error)?;
    let year = identity.taxable_year;
    let period =
        u8::try_from(bir_core::forms::queueable::period_column(&identity.period)).unwrap_or(0);
    Ok(async move {
        let from_profile = draft.clone();
        let mut opened = on_large_stack(move || {
            opened_json(
                kind,
                year,
                period,
                draft,
                from_profile,
                None,
                BTreeSet::new(),
            )
        })
        .and_then(|result| result)
        .map_err(host_error)?;
        // Never a draft: what was filed, kept as it was.
        opened["editable"] = Value::Bool(false);
        opened["filed_original_view"] = json!({
            "status": snapshot.status_at_revert,
            "filed_on": snapshot.confirmed_at.or(snapshot.submitted_at),
        });
        Ok(json(opened))
    })
}

/// A generic lifecycle may be nested under `lifecycle`; serde's flattened form structs read those facts at the
/// top level. Copy the nested keys there for printing without dropping the shape the page handed us.
fn flattened_lifecycle_for_print(draft: &Value) -> Value {
    let mut normalized = draft.clone();
    let Some(lifecycle) = draft["lifecycle"].as_object() else {
        return normalized;
    };
    let Some(out) = normalized.as_object_mut() else {
        return normalized;
    };
    for (key, value) in lifecycle {
        out.entry(key.clone()).or_insert_with(|| value.clone());
    }
    normalized
}

/// The print sheet's field map and receipt page for a draft as saved.
type PrintMapResult = Result<
    (
        BTreeMap<String, String>,
        Option<bir_print::frozen_html::ReceiptPage>,
        bool,
    ),
    HostError,
>;

pub(crate) fn print_map(db: &Database, kind: AgentFormKind, draft: &Value) -> PrintMapResult {
    fn typed<F: serde::de::DeserializeOwned>(draft: &Value) -> Result<F, HostError> {
        serde_json::from_value(draft.clone()).map_err(|error| host_error(error.to_string()))
    }
    use bir_core::forms::dry_run::is_dry_run;
    let draft = &flattened_lifecycle_for_print(draft);
    let res: PrintMapResult = match kind {
        AgentFormKind::Form1601C => out_of_line(|| {
            let d: bir_core::forms::Form1601CDraft = typed(draft)?;
            let page = crate::bir_module::receipt_page(db, d.receipt_id, &d.email_address);
            Ok((
                d.to_print_field_map(),
                page,
                is_dry_run(&d.status, d.submitted_dry_run),
            ))
        }),
        AgentFormKind::Form2551Q => out_of_line(|| {
            let d: bir_core::forms::Form2551QDraft = typed(draft)?;
            let page = crate::bir_module::receipt_page(db, d.receipt_id, &d.email);
            Ok((
                d.to_print_field_map(),
                page,
                is_dry_run(&d.status, d.submitted_dry_run),
            ))
        }),
        AgentFormKind::Queueable(queueable) => {
            bir_core::with_queueable_kind!(queueable, F => out_of_line(|| {
                let d: F = typed(draft)?;
                let page = crate::bir_module::receipt_page(
                    db,
                    d.lifecycle().receipt_id,
                    d.submission_email(),
                );
                Ok((d.print_field_map(), page, is_dry_run(&d.lifecycle().status, d.lifecycle().submitted_dry_run)))
            }))
        }
    };
    let (mut fields, page, test_send) = res?;
    if let Some(slug) = crate::bir_module::print_slug_for(kind.form_code()) {
        let printed_keys = bir_print::frozen_html::printed_writer_keys(slug);
        bir_core::official_xml::apply_print_zero_defaults(
            kind.form_code(),
            &printed_keys,
            &mut fields,
        );
    }
    Ok((fields, page, test_send))
}

/// One stable random key for an unsaved sample or draft copy. The random id, not taxpayer
/// text, is what the window map sees; keeping it by form lets live edits find the sample window.
fn unsaved_preview_key(form_code: &str) -> String {
    thread_local! {
        static KEYS: RefCell<BTreeMap<String, String>> = const { RefCell::new(BTreeMap::new()) };
    }
    KEYS.with(|keys| {
        keys.borrow_mut()
            .entry(form_code.to_string())
            .or_insert_with(|| crate::bir_module::print_preview_key(form_code, None))
            .clone()
    })
}

/// The preview window key for the draft the page holds: its saved row id when it has one
/// (including the filed original an unsaved amendment was copied from), otherwise a random id.
fn print_preview_key_for_draft(form_code: &str, draft: &Value) -> String {
    clearance_report_id(draft).map_or_else(
        || unsaved_preview_key(form_code),
        |id| crate::bir_module::print_preview_key(form_code, Some(id)),
    )
}

fn host_integer(value: &HostValue) -> Option<i64> {
    let number = value.as_number()?;
    (number.fract() == 0.0 && number >= i64::MIN as f64 && number <= i64::MAX as f64)
        .then_some(number as i64)
}

/// The same key read straight from the host argument, before the draft is converted or recomputed.
/// A malformed draft has no saved id, so it looks up only the unsaved key and can still answer false cheaply.
fn print_preview_key_for_host_draft(form_code: &str, draft: &HostValue) -> String {
    let id = draft.get("id").and_then(host_integer).or_else(|| {
        draft
            .get(AMENDMENT_MARK)
            .and_then(|mark| mark.get("id"))
            .and_then(host_integer)
    });
    id.map_or_else(
        || unsaved_preview_key(form_code),
        |id| crate::bir_module::print_preview_key(form_code, Some(id)),
    )
}

/// Print preview of the draft the page holds (save it first). Works from the
/// draft itself, so forms stored under a transaction-date key print too.
fn screen_form_print(arguments: &HostArguments) -> HostResult {
    let code = arguments.string(0)?.to_owned();
    let kind = kind_of(&code)?;
    let opened_dry_run = opened_dry_run_argument(arguments, 1)?;
    let mut draft = flattened_lifecycle_for_print(&draft_argument(arguments, 1)?);
    refuse_sample(&mut draft, "printed")?;
    let preview_key = print_preview_key_for_draft(kind.form_code(), &draft);
    take_amendment_mark(&mut draft);
    let slug = crate::bir_module::print_slug_for(kind.form_code())
        .ok_or_else(|| host_error(format!("Form {code} has no print sheet")))?;
    let identity = agent::identity(kind, &draft).map_err(host_error)?;
    let year = identity.taxable_year;
    with_database(|db| {
        let print_draft = print_draft_with_opened_dry_run(&draft, opened_dry_run);
        let (fields, receipt, test_send) = print_map(db, kind, &print_draft)?;
        crate::bir_module::open_print_preview(
            slug,
            kind.form_code(),
            year,
            &preview_key,
            &fields,
            receipt.as_ref(),
            test_send,
        )
    })
}

/// The page's draft (argument 1) with its staged edits (argument 2, the
/// boxes opened with Edit as argument 3) applied to a copy, recomputed, in
/// memory. A Form library sample's mark comes back with the held boxes the
/// edits did not fill, which print blank as the page shows them.
fn draft_with_staged_edits(
    kind: AgentFormKind,
    arguments: &HostArguments,
) -> Result<(Value, Option<SampleMark>, bool, String), HostError> {
    let opened_dry_run = opened_dry_run_argument(arguments, 1)?;
    let mut draft = draft_argument(arguments, 1)?;
    let preview_key = print_preview_key_for_draft(kind.form_code(), &draft);
    let mut sample = take_sample_mark(&mut draft);
    take_amendment_mark(&mut draft);
    if let Some(edits) = arguments.value(2).ok().and_then(|v| v.as_object()) {
        let edits: Map<String, Value> =
            edits.iter().map(|(k, v)| (k.clone(), to_json(v))).collect();
        if !edits.is_empty() {
            let unlocked = unlocked_argument(arguments, 3);
            let rejected =
                apply_screen_edits(kind, &mut draft, &edits, true, &unlocked).unwrap_or_default();
            let _ = agent::compute(kind, &mut draft);
            if let Some(mark) = &mut sample {
                mark.blank
                    .retain(|key| !edits.contains_key(key) || rejected.contains_key(key));
            }
        }
    }
    Ok((draft, sample, opened_dry_run, preview_key))
}

/// The print sheet's fields for `draft`; a sample's held boxes print blank.
fn page_print_map(
    db: &Database,
    kind: AgentFormKind,
    draft: &Value,
    sample: Option<&SampleMark>,
    opened_dry_run: bool,
) -> PrintMapResult {
    // A Form library sample is unsaved and cannot be a worker's test send. A return uses the fact its page read
    // when it opened; a filed original keeps its own earlier facts.
    let print_draft = if sample.is_some() {
        draft.clone()
    } else {
        print_draft_with_opened_dry_run(draft, opened_dry_run)
    };
    let (mut fields, receipt, test_send) = print_map(db, kind, &print_draft)?;
    if let Some(mark) = sample {
        for key in &mark.blank {
            if let Some(value) = fields.get_mut(key) {
                value.clear();
            }
        }
    }
    Ok((fields, receipt, test_send))
}

/// Print preview of a Form library sample as the page holds it (decided
/// 2026-10-22): its draft with the staged edits, in memory, its held boxes
/// blank. It needs no period and writes nothing to the database: no return
/// is stored. Edits then reach it through `screen_form_preview_sync`.
fn screen_form_print_sample(arguments: &HostArguments) -> HostResult {
    let code = arguments.string(0)?.to_owned();
    let kind = kind_of(&code)?;
    let (draft, sample, opened_dry_run, preview_key) = draft_with_staged_edits(kind, arguments)?;
    if sample.is_none() {
        return Err(host_error(format!(
            "Form {code}: only a Form library sample previews unsaved; print a return with screen_form_print"
        )));
    }
    let slug = crate::bir_module::print_slug_for(kind.form_code())
        .ok_or_else(|| host_error(format!("Form {code} has no print sheet")))?;
    let identity = agent::identity(kind, &draft).map_err(host_error)?;
    with_database(|db| {
        let (fields, receipt, test_send) =
            page_print_map(db, kind, &draft, sample.as_ref(), opened_dry_run)?;
        crate::bir_module::open_print_preview(
            slug,
            kind.form_code(),
            identity.taxable_year,
            &preview_key,
            &fields,
            receipt.as_ref(),
            test_send,
        )
    })
}

/// Live sync form -> preview: apply the page's staged edits to a copy of the
/// draft, fill the frozen sheet in memory, staticize it, and hand it to the
/// open preview window for this form (which re-renders only changed sheets).
/// A Form library sample's preview follows it the same way, held boxes blank.
fn screen_form_preview_sync(arguments: &HostArguments) -> HostResult {
    let started = std::time::Instant::now();
    let code = arguments.string(0)?.to_owned();
    let kind = kind_of(&code)?;
    let preview_key = print_preview_key_for_host_draft(kind.form_code(), arguments.value(1)?);
    if !crate::hooks::hooks().print_preview_has_live(&preview_key) {
        return Ok(HostValue::Bool(false));
    }
    let (draft, sample, opened_dry_run, parsed_preview_key) =
        draft_with_staged_edits(kind, arguments)?;
    debug_assert_eq!(parsed_preview_key, preview_key);
    let slug = crate::bir_module::print_slug_for(kind.form_code())
        .ok_or_else(|| host_error(format!("Form {code} has no print sheet")))?;
    with_database(|db| {
        let (fields, receipt, test_send) =
            page_print_map(db, kind, &draft, sample.as_ref(), opened_dry_run)?;
        let slug = slug.to_string();
        // Template fill + prepare + staticize run off the UI thread.
        let produce = Box::new(move || {
            crate::bir_module::preview_document(&slug, &fields, receipt.as_ref(), test_send)
                .unwrap_or_default()
        });
        crate::hooks::hooks().print_preview_live_update(&preview_key, produce, started);
        Ok(HostValue::Bool(true))
    })
}

/// Queue the saved draft the page holds for background submission. 1601C and
/// 2551Q use their own queue path (`queue_form_draft`); every other form is
/// queued from the draft itself, after it validates.
/// What a fact not set does to Queue on `draft` (decision 3): the blocking
/// ones and the warnings, decided from the form's own required flags and
/// the return's state ([`fact_asks::checks`]). The draft is computed and
/// validated on a copy.
pub(crate) fn fact_queue_checks(
    db: &Database,
    kind: AgentFormKind,
    draft: &Value,
) -> Result<Vec<fact_asks::Check>, String> {
    let Some(facts) = fact_asks::context_of(db, kind, draft) else {
        return Ok(Vec::new());
    };
    if agent::identity(kind, draft)?.status != FilingStatus::Draft {
        return Ok(Vec::new());
    }
    let checked = rows_1604::checked_rows(db, kind, draft);
    let mut draft = draft.clone();
    let (draft, values, errors) = on_large_stack(move || {
        evaluate_here(kind, &mut draft, &checked).map(|(values, errors, _)| (draft, values, errors))
    })??;
    let fields = fact_asks::error_fields(&errors);
    Ok(fact_asks::checks(kind, &facts, &draft, &values, &fields))
}

/// Refuse to queue `draft` while a fact not set changes what it files.
pub(crate) fn refuse_unset_facts(
    db: &Database,
    kind: AgentFormKind,
    draft: &Value,
) -> Result<(), HostError> {
    let blocks: Vec<String> = fact_queue_checks(db, kind, draft)
        .map_err(host_error)?
        .into_iter()
        .filter(|check| check.blocks)
        .map(|check| check.message)
        .collect();
    if blocks.is_empty() {
        Ok(())
    } else {
        Err(host_error(blocks.join(" ")))
    }
}

/// [`refuse_unset_facts`] for a stored typed draft (`queue_form_draft`).
pub(crate) fn refuse_unset_facts_of<T: serde::Serialize>(
    db: &Database,
    form_code: &str,
    draft: &T,
) -> Result<(), HostError> {
    let kind = kind_of(form_code)?;
    let draft = serde_json::to_value(draft).map_err(|error| host_error(error.to_string()))?;
    refuse_unset_facts(db, kind, &draft)
}

/// The page's Queue asks first: `blocks` (the messages, on their rows, that
/// stop Queue) and `warns` (said once in the Queue confirmation).
fn screen_form_queue_check(arguments: &HostArguments) -> HostResult {
    let kind = kind_of(arguments.string(0)?)?;
    let mut draft = draft_argument(arguments, 1)?;
    if take_sample_mark(&mut draft).is_some() {
        return Ok(json(json!({ "blocks": [], "warns": [] })));
    }
    take_amendment_mark(&mut draft);
    let checks = with_database(|db| {
        settle_trigger_flag(db, kind, &mut draft).map_err(host_error)?;
        reapply_penalty_context(db, kind, &mut draft).map_err(host_error)?;
        fact_queue_checks(db, kind, &draft).map_err(host_error)
    })?;
    let warns: Vec<&str> = checks
        .iter()
        .filter(|check| !check.blocks)
        .map(|check| check.message.as_str())
        .collect();
    Ok(json(json!({
        "blocks": fact_asks::block_errors(&checks),
        "warns": warns,
    })))
}

/// Remember the "Save to profile?" answer for a taxpayer, year and field
/// (Q1·a): `profile_ask:<tin>:<year>:<field>` in the host settings, so the
/// page asks each field once. The return itself is not changed; a field
/// of a later tax year asks again.
fn screen_form_profile_asked(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    // The key is `profile_ask:<tin>:…`, read back with the return's own
    // compact TIN: anything else could never be asked again or could
    // reach another taxpayer's prefix.
    let is_tin = tin.chars().all(|c| c.is_ascii_digit())
        && bir_core::naming::Tin::parse_digits(&tin)
            .is_some_and(|parsed| bir_core::validation::validate_tin(&parsed));
    if !is_tin {
        return Err(host_error("tin is not a TIN of 12 to 14 digits"));
    }
    let year =
        u16::try_from(arguments.integer(1)?).map_err(|_| host_error("year is out of range"))?;
    let field = arguments.string(2)?.to_owned();
    let answer = arguments.string(3)?;
    if !matches!(answer, "save" | "only") {
        return Err(host_error("answer must be \"save\" or \"only\""));
    }
    if field.is_empty() || field.contains(':') {
        return Err(host_error("field is not a profile field id"));
    }
    with_database(|db| {
        fact_asks::remember_profile_asked(db, &tin, year, &field, answer)
            .map_err(|error| host_error(error.to_string()))
    })?;
    Ok(json(Value::Null))
}

/// "Save to profile too" (decision 8): the profile boxes `keys` of a saved
/// Draft go to the tax profile through the function that owns each field
/// (the name: `update_taxpayer`; RDO, address, ZIP, phone, email:
/// `update_branch`, as this branch's own value; the line of business:
/// `set_year_facts`). Those boxes then equal the profile again: they are
/// no longer edited on this return, and the return is saved. A box that
/// shows a fact (B9) goes the same way: the birth date through
/// `update_taxpayer`; the start date, the EOPT tier, the income type, the
/// withholding category and the usual ATC through `set_year_facts`, each as
/// the profile takes the box's answer ([`fact_asks::answer`]). A box with
/// no safe write path, or an answer with no profile meaning, is refused,
/// and nothing is written.
fn screen_form_save_to_profile(arguments: &HostArguments) -> HostResult {
    use bir_core::tax_profile::{BranchUpdate, FieldSetting, TaxpayerUpdate, YearFactsPatch};
    use fact_asks::ProfileField;
    let kind = kind_of(arguments.string(0)?)?;
    let year =
        u16::try_from(arguments.integer(1)?).map_err(|_| host_error("year is out of range"))?;
    let period = page_period(kind.form_code(), arguments.integer(2)?).map_err(host_error)?;
    let mut draft = draft_argument(arguments, 3)?;
    refuse_sample(&mut draft, "saved to the tax profile")?;
    if take_amendment_mark(&mut draft).is_some() {
        return Err(host_error(
            "an amended return's boxes are not saved to the tax profile; change them there",
        ));
    }
    let keys: Vec<String> = unlocked_argument(arguments, 4).into_iter().collect();
    let identity = agent::identity(kind, &draft).map_err(host_error)?;
    if identity.status != FilingStatus::Draft {
        return Err(host_error("this return is no longer a draft"));
    }
    if draft["id"].is_null() {
        return Err(host_error("Save the return first."));
    }
    // A fact box is a save path only when the filer can write it (Q1 P1b):
    // a derived or read-only box that shows the fact is not one.
    let boxed = fact_asks::boxed_boxes(kind);
    let boxed_fact_keys: BTreeSet<&str> = boxed
        .iter()
        .filter(|(_, field)| matches!(field, ProfileField::Fact(_)))
        .map(|(key, _)| key.as_str())
        .collect();
    let mut fields: Vec<(String, ProfileField)> = Vec::new();
    for key in &keys {
        let field = fact_asks::profile_field(kind, key).ok_or_else(|| {
            host_error(format!(
                "{key} cannot be saved to the tax profile from here"
            ))
        })?;
        if matches!(field, ProfileField::Fact(_)) && !boxed_fact_keys.contains(key.as_str()) {
            return Err(host_error(format!(
                "{key} cannot be saved to the tax profile from here"
            )));
        }
        if !fields.iter().any(|(_, known)| *known == field) {
            fields.push((key.clone(), field));
        }
    }
    let text = |path: &str| {
        draft
            .pointer(path)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let address = ProfileField::Branch(bir_core::tax_profile::BranchField::RegisteredAddress);
    let writes: Vec<(ProfileField, String)> = fields
        .iter()
        .filter(|(_, field)| !matches!(field, ProfileField::Fact(_)))
        .map(|(_, field)| {
            let first = text(field.path());
            let second = text("/registered_address_2");
            let value = if *field == address && !second.is_empty() {
                format!("{first} {second}").trim().to_string()
            } else {
                first
            };
            (*field, value)
        })
        .collect();
    let tin = identity.tin.clone();
    let saved = with_database(|db| {
        let mut branch = BTreeMap::new();
        let mut notes = Vec::new();
        let inherited = fact_asks::context(db, &tin, year)
            .map(|facts| facts.inherited)
            .unwrap_or_default();
        // B9: what the profile takes for each fact box, read before anything
        // is written, so one refused answer leaves the profile as it was.
        let facts: Vec<bir_core::tax_profile::Fact> = fields
            .iter()
            .filter_map(|(_, field)| match field {
                ProfileField::Fact(fact) => Some(*fact),
                _ => None,
            })
            .collect();
        let mut answers = Vec::new();
        if !facts.is_empty() {
            let profile = db
                .get_profile_for_year(&tin, year)
                .map_err(|error| host_error(error.to_string()))?
                .ok_or_else(|| host_error(format!("no taxpayer profile with TIN {tin}")))?;
            let made = |profile: &TaxpayerProfile| {
                load_draft(db, kind, profile, year, period, true, None).ok()
            };
            for fact in facts {
                let answer = fact_asks::answer(kind, fact, &draft, &profile, &made)
                    .ok_or_else(|| host_error("That answer cannot be saved to the tax profile."))?;
                answers.push((fact, answer, profile.atc_codes.clone()));
            }
        }
        for (fact, answer, atc_codes) in answers {
            use bir_core::tax_profile::Fact;
            use fact_asks::Answer;
            let patch = match (fact, answer) {
                (Fact::BirthDate, Answer::Date(date)) => {
                    db.update_taxpayer(
                        &tin[..tin.len().min(9)],
                        TaxpayerUpdate {
                            name: None,
                            taxpayer_type: None,
                            birth_date: Some(Some(date)),
                        },
                    )
                    .map_err(|error| host_error(error.to_string()))?;
                    continue;
                }
                (_, Answer::Date(date)) => YearFactsPatch {
                    business_start_date: Some(Some(date)),
                    ..YearFactsPatch::default()
                },
                (_, Answer::Tier(tier)) => YearFactsPatch {
                    eopt_tier: Some(Some(tier)),
                    ..YearFactsPatch::default()
                },
                (_, Answer::Classification(class)) => YearFactsPatch {
                    tax_classification: Some(Some(class)),
                    ..YearFactsPatch::default()
                },
                (_, Answer::Government(yes)) => YearFactsPatch {
                    is_government_withholding_entity: Some(Some(yes)),
                    ..YearFactsPatch::default()
                },
                // The usual ATC of this form's kind; the profile's other
                // codes (another tax type's) stay.
                (_, Answer::Atc(code)) => {
                    let mut codes: Vec<String> = atc_codes
                        .into_iter()
                        .filter(|other| !fact_asks::same_atc_family(other, &code))
                        .collect();
                    codes.push(code);
                    YearFactsPatch {
                        atc_codes: Some(codes),
                        ..YearFactsPatch::default()
                    }
                }
            };
            db.set_year_facts(&tin, year, &patch)
                .map_err(|error| host_error(error.to_string()))?;
        }
        for (field, value) in writes {
            match field {
                ProfileField::Name => {
                    db.update_taxpayer(
                        &tin[..tin.len().min(9)],
                        TaxpayerUpdate {
                            name: Some(value),
                            taxpayer_type: None,
                            birth_date: None,
                        },
                    )
                    .map_err(|error| host_error(error.to_string()))?;
                }
                ProfileField::Branch(which) => {
                    if inherited.contains(&which) {
                        notes.push(format!(
                            "This branch used the head office's {}; it now has its own.",
                            field.label()
                        ));
                    }
                    branch.insert(which, FieldSetting::Override(value));
                }
                ProfileField::LineOfBusiness => {
                    let patch = YearFactsPatch {
                        line_of_business: Some(Some(value)),
                        ..YearFactsPatch::default()
                    };
                    db.set_year_facts(&tin, year, &patch)
                        .map_err(|error| host_error(error.to_string()))?;
                }
                // Written above, from the box's own answer.
                ProfileField::Fact(_) => {}
            }
        }
        if !branch.is_empty() {
            db.update_branch(
                &tin,
                BranchUpdate {
                    name: None,
                    fields: branch,
                },
            )
            .map_err(|error| host_error(error.to_string()))?;
        }
        // The boxes equal the profile again: not edited on this return, at
        // the profile's value, and the baseline the profile as it is now.
        let profile = db
            .get_profile_for_year(&tin, year)
            .map_err(|error| host_error(error.to_string()))?
            .ok_or_else(|| host_error(format!("no taxpayer profile with TIN {tin}")))?;
        let from_profile =
            load_draft(db, kind, &profile, year, period, true, None).map_err(host_error)?;
        let def = kind.definition();
        // A fact box keeps what the return holds (the profile now makes the
        // same, or the form derives it its own way: 1701's Item 6).
        let mut paths: BTreeSet<&str> = fields
            .iter()
            .filter(|(_, field)| !matches!(field, ProfileField::Fact(_)))
            .map(|(_, field)| field.path())
            .collect();
        if paths.contains("/registered_address") {
            paths.insert("/registered_address_2");
        }
        let pools = combs::pools(kind.form_code());
        let written = |key: &str| {
            bound_paths(def, key)
                .iter()
                .any(|path| paths.contains(path))
                || pools.values().any(|pool| {
                    pool.keys.iter().any(|k| k == key)
                        && pool
                            .keys
                            .iter()
                            .any(|k| bound_paths(def, k).iter().any(|path| paths.contains(path)))
                })
        };
        let edits: Vec<String> = profile_edits(&draft)
            .into_iter()
            .filter(|key| !written(key) && !keys.contains(key))
            .collect();
        let pointer = profile_edits_pointer(&draft);
        set_draft_path(&mut draft, &pointer, json!(edits));
        for path in &paths {
            if let (Some(want), Some(_)) = (from_profile.pointer(path), draft.pointer(path)) {
                set_draft_path(&mut draft, path, want.clone());
            }
        }
        set_profile_baseline(kind, &mut draft, &from_profile);
        settle_trigger_flag(db, kind, &mut draft).map_err(host_error)?;
        reapply_penalty_context(db, kind, &mut draft).map_err(host_error)?;
        refuse_replacing_a_stored_return(db, kind, &draft).map_err(host_error)?;
        let before_notices = pending_notices_before_save(db, &draft);
        let inline_clearances = reported_inline_clearances(draft["id"].as_i64());
        let incoming = draft.clone();
        let saved = agent::save_draft_with_clearance_context(
            kind,
            db,
            &mut draft,
            incoming,
            inline_clearances.clone(),
        )
        .map_err(host_error);
        if let Ok(id) = saved {
            mark_inline_clearances_seen(db, id, before_notices, &inline_clearances);
            clear_inline_clearances(id);
        }
        saved?;
        Ok(notes)
    })?;
    agent::compute(kind, &mut draft).map_err(host_error)?;
    let values = values_json(kind, &draft).map_err(host_error)?;
    let pool_texts = combs::pool_texts(kind, &draft);
    Ok(json(json!({
        "draft": draft,
        "values": values,
        "pools": pool_texts,
        "saved": fields.iter().map(|(_, field)| field.label()).collect::<Vec<_>>(),
        "notes": saved,
    })))
}

fn screen_form_queue(arguments: &HostArguments) -> HostResult {
    let code = arguments.string(0)?.to_owned();
    if !bir_core::forms::can_queue_for_submission(&code) {
        return Err(host_error(format!(
            "{code} cannot be queued for submission yet"
        )));
    }
    let kind = kind_of(&code)?;
    let mut draft = draft_argument(arguments, 1)?;
    refuse_sample(&mut draft, "queued")?;
    take_amendment_mark(&mut draft);
    let AgentFormKind::Queueable(queueable) = kind else {
        return Err(host_error(format!(
            "{code} is queued with queue_form_draft (month or quarter)"
        )));
    };
    let queued = with_database(|db| {
        settle_trigger_flag(db, kind, &mut draft).map_err(host_error)?;
        reapply_penalty_context(db, kind, &mut draft).map_err(host_error)?;
        if !draft["id"].is_null() {
            refuse_unset_facts(db, kind, &draft)?;
        }
        bir_core::with_queueable_kind!(queueable, F => out_of_line(|| {
            let mut typed: F = serde_json::from_value(draft.clone())
                .map_err(|error| host_error(error.to_string()))?;
            if typed.draft_id().is_none() {
                return Err(host_error("Save the draft before queueing it."));
            }
            typed
                .queue(bir_core::filing_queue::QueueAuthSource::Gui)
                .map_err(|errors| {
                    host_error(
                        errors
                            .iter()
                            .map(|(field, message)| format!("{field}: {message}"))
                            .collect::<Vec<_>>()
                            .join("; "),
                    )
                })?;
            db.save_queued_queueable(&typed)
                .map(|id| HostValue::Number(id as f64))
                .map_err(|error| host_error(error.to_string()))
        }))
    })?;
    crate::bir_module::wake_submission_worker();
    Ok(queued)
}

/// Take a queued return out of the queue so it is an editable draft again.
/// 1601C and 2551Q use `cancel_queued`.
fn screen_form_cancel_queue(arguments: &HostArguments) -> HostResult {
    let code = arguments.string(0)?.to_owned();
    let kind = kind_of(&code)?;
    let mut draft = draft_argument(arguments, 1)?;
    refuse_sample(&mut draft, "taken out of the queue")?;
    let AgentFormKind::Queueable(queueable) = kind else {
        return Err(host_error(format!(
            "{code} is cancelled with cancel_queued"
        )));
    };
    let cancelled = with_database(|db| {
        settle_trigger_flag(db, kind, &mut draft).map_err(host_error)?;
        reapply_penalty_context(db, kind, &mut draft).map_err(host_error)?;
        bir_core::with_queueable_kind!(queueable, F => out_of_line(|| {
            let typed: F = serde_json::from_value(draft.clone())
                .map_err(|error| host_error(error.to_string()))?;
            db.cancel_queued_queueable(&typed)
                .map(|_| HostValue::Null)
                .map_err(|error| host_error(error.to_string()))
        }))
    })?;
    crate::bir_module::wake_submission_worker();
    Ok(cancelled)
}

/// The period column the draft is stored under, which is what the queue and
/// print host functions look it up by. It differs from the page's period on
/// the forms keyed by a transaction date (`MMDD`: 2000OT, 2200AN, 2200C,
/// 2200S, 2552) and by a quarter the return names itself.
fn stored_period(kind: AgentFormKind, draft: &Value) -> Option<i64> {
    agent::identity(kind, draft)
        .ok()
        .map(|identity| bir_core::forms::queueable::period_column(&identity.period))
}

#[cfg(test)]
mod tests {
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use super::*;
    use crate::bir_module::{module, use_ephemeral_database};

    // PR 4: 2000, 2553 and 2550M against their printed sheets.
    mod dst_pt_vat;
    // PR 5: 1701Q and 1702Q against their printed sheets.
    mod income_q;
    // 1602Q Item 20: the official form leaves it enabled in every amended state.
    mod item20_1602q;
    // PR 6: 1604C, 1604F and 1604E against their printed sheets.
    mod annual_1604;
    // PR 8: 1702RT, 1702MX, 1702EX and 1707A against their printed sheets.
    mod annual_corporate;
    // PR 9: 0605, 1606, 1706, 1707, 2000OT and 2552 against their printed
    // sheets.
    mod as_needed;
    // PR 10: 1800 and 1801 against their printed sheets.
    mod donor_estate;
    // PR 11: 2200A, 2200AN, 2200C, 2200M, 2200P, 2200S and 2200T against
    // their printed sheets, and decision D8.
    mod excise;
    // PR 14: unticking a ticked answer never fails an edit (P4-18): the
    // sweep and its recorder, then the rule's own tests.
    mod radio_untick;
    mod radio_untick_rule;
    // The amended-return previous-payment gates.
    mod previous_payment;
    // PR 15: the shared effective-lock table pinned core-side (P4-19).
    mod agent_locks;
    // The carry rule's page-side inputs, pinned core-side.
    mod agent_carry;
    // A new return starts with the previous return's answers.
    mod carry;
    // Tax facts a return asks for, Queue's rule, "Save to profile too" and
    // a filed return's profile line (decisions 3, 5 and 8).
    mod fact_asks;
    // Form fields PR 1: 0605's split dates and official code picks on a
    // new return (bugs B1 and B2).
    mod fields_0605;
    // Form fields PR 1 handoff 2: writes to shut boxes are refused with
    // the box's own tag (bug B16).
    mod shut_writes;
    // The decimal-drop fault: count-labelled decimal amounts are never the
    // digits-only box, and a whole box refuses a decimal part.
    mod input_decimal;
    // Form fields PR 1 handoff 2: a code off a select's list is refused
    // on every form (bug B17).
    mod sel_lists;
    mod unfillable;
    // Every form's RDO box offers the RDO catalog, never 1601C's leftover
    // "000" option script; "000" is no RDO.
    mod rdo_lists;
    // Gated schedule/specification boxes across the annual, creditable and
    // percentage returns.
    mod gated_rows;
    // Inline clearings shown by a fill are acknowledged by its save.
    mod inline_clearances;

    const TIN: &str = "12345678800000";
    const YEAR: i64 = 2026;

    /// A fictional corporation that withholds and is VAT-registered.
    fn install_profile() {
        let profile: TaxpayerProfile = serde_json::from_value(json!({
            "id": null,
            "full_name": "Example Trading Corp",
            "tin": {"segment1": "123", "segment2": "456", "segment3": "788", "branch": "00000"},
            "rdo_code": "039",
            "line_of_business": "Wholesale trading",
            "registered_address": "1 Example Street, Quezon City",
            "zip_code": "1100",
            "phone": "0281234567",
            "email": "books@example.com",
            "default_form_type": "1601C",
            "taxpayer_type": "Corporation",
            "is_vat_registered": true,
            "has_employees": true,
            "withholds_compensation": true,
            "withholds_expanded": true,
            "birth_date": "1980-02-03",
            "business_start_date": "2015-01-02",
        }))
        .expect("fictional profile parses");
        with_database(|db| {
            db.save_profile(profile)
                .map(|_| ())
                .map_err(|error| HostError::new(error.to_string()))
        })
        .expect("profile saves");
    }

    fn setup() {
        use_ephemeral_database();
        clear_trigger_records();
        install_profile();
    }

    /// The years whose 2200AN page JSON the next open fails to build (an
    /// opened_json failure, for the offer test).
    static FAIL_RENDER_YEARS: std::sync::Mutex<BTreeSet<i64>> =
        std::sync::Mutex::new(BTreeSet::new());

    pub(super) fn render_fails(draft: &Value) -> bool {
        draft["year"].as_i64().is_some_and(|year| {
            FAIL_RENDER_YEARS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .contains(&year)
        }) && draft.get("place_of_removal").is_some()
            && draft["tin"] == TIN
    }

    /// A fresh database starts a fresh session: no typed parts carry over
    /// from an earlier setup. Offered day keys are process-wide and name
    /// their own sample, so they need no clearing (clearing them would
    /// race a test running beside this one).
    fn clear_trigger_records() {
        SEEDED_PARTS.with(|seeded| seeded.borrow_mut().clear());
        TYPED_PARTS.with(|parts| parts.borrow_mut().clear());
    }

    /// What an app restart does to the host's in-memory trigger records.
    fn restart() {
        clear_trigger_records();
    }

    fn type_parts(code: &str, draft: &Value, parts: &[(&str, &str)]) -> Value {
        let mut draft = draft.clone();
        for (path, value) in parts {
            let key = key_bound_to(code, path);
            draft = fill(code, &draft, json!({ key: value }))["draft"].clone();
        }
        draft
    }

    fn ymd(y: i32, m: u32, day: u32) -> Option<chrono::NaiveDate> {
        chrono::NaiveDate::from_ymd_opt(y, m, day)
    }

    const SALE: [(&str, &str); 3] = [
        ("/transaction_month", "09"),
        ("/transaction_day", "18"),
        ("/transaction_year", "2026"),
    ];

    /// Round 5, finding 1: a dated 1606 or 1706, after a restart, keeps its
    /// date when one part is edited: the stored row's typed parts are
    /// durable (`trigger_parts_typed`, and the flag), so the new day joins
    /// them and the return stays dated, by the new date. The excise
    /// control (2200A) behaves the same.
    #[test]
    fn a_part_edited_after_a_restart_keeps_the_return_dated() {
        for code in ["1606", "1706"] {
            setup_taxpayer_filing(&[code]);
            let draft = type_parts(code, &open(code, 1)["draft"], &SALE);
            let id = stored_id(&save(code, &draft));
            assert_eq!(stored_trigger(id), ymd(2026, 9, 18), "{code}");
            restart();
            let opened = open(code, 1);
            let edited = type_parts(code, &opened["draft"], &[("/transaction_day", "20")]);
            assert_eq!(
                edited["trigger_date_entered"], true,
                "{code}: dated on the page too"
            );
            save(code, &edited);
            assert_eq!(stored_trigger(id), ymd(2026, 9, 20), "{code}: the new date");
        }
        setup_taxpayer_filing(&["2200A"]);
        let draft = type_parts("2200A", &open("2200A", 9)["draft"], &[("/day", "18")]);
        let id = stored_id(&save("2200A", &draft));
        restart();
        let edited = type_parts("2200A", &open("2200A", 9)["draft"], &[("/day", "20")]);
        save("2200A", &edited);
        assert_eq!(stored_trigger(id), ymd(2026, 9, 20));
    }

    /// Round 5, finding 2: typing over two sessions completes the date.
    #[test]
    fn partial_typing_across_a_restart_completes() {
        setup_taxpayer_filing(&["1606"]);
        let first = type_parts("1606", &open("1606", 1)["draft"], &SALE[..2]);
        let saved = save("1606", &first);
        let id = stored_id(&saved);
        assert_eq!(stored_trigger(id), None, "two parts: undated");
        assert_eq!(
            saved["draft"]["trigger_parts_typed"],
            json!(["transaction_day", "transaction_month"]),
            "the typed parts are stored"
        );
        restart();
        let second = type_parts("1606", &open("1606", 1)["draft"], &SALE[2..]);
        save("1606", &second);
        assert_eq!(
            stored_trigger(id),
            ymd(2026, 9, 18),
            "all three, one session later"
        );
    }

    /// D4's generic open migration uses the same guarded save as the page:
    /// on a trigger-date form the host's typed-date state is settled before
    /// the recompute saves the cleared row.
    #[test]
    fn an_open_gate_migration_settles_a_trigger_date_before_saving() {
        setup_taxpayer_filing(&["1606"]);
        let draft = type_parts("1606", &open("1606", 1)["draft"], &SALE);
        let mut migration = draft.clone();
        migration
            .as_object_mut()
            .unwrap()
            .remove("trigger_parts_typed");
        migration
            .as_object_mut()
            .unwrap()
            .remove("trigger_date_entered");
        with_database(|db| {
            save_open_gate_migration(
                db,
                AgentFormKind::Queueable(QueueableKind::Form1606),
                &mut migration,
            )
            .map_err(host_error)
        })
        .unwrap();
        assert_eq!(
            migration["trigger_parts_typed"],
            json!(["transaction_day", "transaction_month", "transaction_year"])
        );
        assert_eq!(migration["trigger_date_entered"], true);
        let id = migration["id"].as_i64().unwrap();
        assert_eq!(stored_trigger(id), ymd(2026, 9, 18));
    }

    /// Round 5: a client-sent `trigger_parts_typed` is ignored: the host
    /// keeps only the stored row's parts and its own typed writes.
    #[test]
    fn a_client_forged_parts_field_is_ignored() {
        setup_taxpayer_filing(&["1606"]);
        let mut forged = open("1606", 1)["draft"].clone();
        forged["trigger_parts_typed"] =
            json!(["transaction_day", "transaction_month", "transaction_year"]);
        forged["trigger_date_entered"] = json!(true);
        let saved = save("1606", &forged);
        assert!(saved["draft"].get("trigger_parts_typed").is_none());
        assert!(saved["draft"].get("trigger_date_entered").is_none());
        assert_eq!(stored_trigger(stored_id(&saved)), None);
    }

    /// Round 5, item 19: clearing a typed part takes it out of the typed
    /// set, and the flag follows the complete-set rule.
    #[test]
    fn clearing_a_part_undates_the_return() {
        setup_taxpayer_filing(&["1606"]);
        let dated = type_parts("1606", &open("1606", 1)["draft"], &SALE);
        assert_eq!(dated["trigger_date_entered"], true);
        // The day box takes a whole number, so the page clears it to 0 (a
        // blank text is refused as "must be a whole number").
        let cleared = type_parts("1606", &dated, &[("/transaction_day", "0")]);
        assert_eq!(cleared["transaction_day"], 0);
        assert!(cleared.get("trigger_date_entered").is_none(), "{cleared}");
        assert_eq!(
            cleared["trigger_parts_typed"],
            json!(["transaction_month", "transaction_year"])
        );
        let id = stored_id(&save("1606", &cleared));
        assert_eq!(stored_trigger(id), None);
        let again = type_parts("1606", &cleared, &[("/transaction_day", "21")]);
        assert_eq!(again["trigger_date_entered"], true);
    }

    /// Round 5, item 7: a draft without `created_at` gets no typed state:
    /// its writes record nothing, it never shares another draft's key, and
    /// a save stores neither field.
    #[test]
    fn a_draft_without_created_at_gets_no_typed_state() {
        setup_taxpayer_filing(&["1606"]);
        let mut draft = open("1606", 1)["draft"].clone();
        draft.as_object_mut().unwrap().remove("created_at");
        let kind = kind_of("1606").unwrap();
        assert_eq!(draft_key(kind, &draft), None);
        let mut written = draft.clone();
        for (path, value) in SALE {
            set_draft_path(&mut written, path, json!(value.parse::<u32>().unwrap()));
            mark_trigger_date(kind, &mut written, &key_bound_to("1606", path));
        }
        assert!(written.get("trigger_date_entered").is_none());
        assert!(written.get("trigger_parts_typed").is_none());
        assert!(TYPED_PARTS.with(|parts| parts.borrow().is_empty()));
        with_database(|db| settle_trigger_flag(db, kind, &mut written).map_err(HostError::new))
            .unwrap();
        assert!(written.get("trigger_date_entered").is_none());
        assert!(written.get("trigger_parts_typed").is_none());
    }

    /// Round 5, item 5: an open that fails keeps the offer it would have
    /// used; the next open of the same offer dates the return.
    #[test]
    fn a_failing_open_keeps_the_offer() {
        setup_taxpayer_filing(&["2200AN"]);
        let answer = sample_period(TIN, "2200AN", typed_month("2200AN", Some("14")));
        let opens = answer["opens"].clone();
        let from = opens["new_key_from"].as_str().unwrap().to_string();
        let offer = ((String::from("2200AN"), TIN.to_string(), from), 2026, 914);
        // The open's last fallible step (reading the amendment history)
        // fails after the offer was found.
        raw_exec(
            "ALTER TABLE amendment_snapshots RENAME TO amendment_snapshots_away",
            &[],
        );
        let failed = call_async(
            "screen_form_open",
            vec![
                TIN.into(),
                "2200AN".into(),
                json(opens["year"].clone()),
                json(opens["period"].clone()),
                HostValue::Null,
                json(opens["new_key"].clone()),
                json(opens["new_key_from"].clone()),
            ],
        );
        assert!(failed.is_err(), "the open fails: {failed:?}");
        assert!(issued_offers().contains(&offer), "the offer is kept");
        raw_exec(
            "ALTER TABLE amendment_snapshots_away RENAME TO amendment_snapshots",
            &[],
        );
        let opened = open_from("2200AN", &opens);
        assert_eq!(opened["draft"]["trigger_date_entered"], true);
        assert!(
            !issued_offers().contains(&offer),
            "spent by the open that succeeded"
        );
    }

    /// Round 6, F3: an open whose page JSON fails to build (opened_json)
    /// keeps the offer; the next open spends it.
    #[test]
    fn an_open_whose_page_fails_to_build_keeps_the_offer() {
        setup_taxpayer_filing(&["2200AN"]);
        let mut parts = Map::new();
        for (key, part) in sample_period_parts(kind_of("2200AN").unwrap()) {
            match part {
                PeriodPart::Year => parts.insert(key, json!("2031")),
                PeriodPart::Month => parts.insert(key, json!("09")),
                PeriodPart::Day => parts.insert(key, json!("14")),
                _ => None,
            };
        }
        let answer = sample_period(TIN, "2200AN", Value::Object(parts));
        let opens = answer["opens"].clone();
        let from = opens["new_key_from"].as_str().unwrap().to_string();
        let offer = ((String::from("2200AN"), TIN.to_string(), from), 2031, 914);
        assert!(issued_offers().contains(&offer));
        FAIL_RENDER_YEARS.lock().unwrap().insert(2031);
        let failed = call_async(
            "screen_form_open",
            vec![
                TIN.into(),
                "2200AN".into(),
                json(opens["year"].clone()),
                json(opens["period"].clone()),
                HostValue::Null,
                json(opens["new_key"].clone()),
                json(opens["new_key_from"].clone()),
            ],
        );
        FAIL_RENDER_YEARS.lock().unwrap().remove(&2031);
        assert!(failed.is_err(), "the page fails to build: {failed:?}");
        assert!(issued_offers().contains(&offer), "the offer is kept");
        let opened = open_from("2200AN", &opens);
        assert_eq!(opened["draft"]["trigger_date_entered"], true);
        assert!(!issued_offers().contains(&offer), "spent");
    }

    /// Round 6, F4: an amendment seeds its filed return's typed parts, even
    /// when the filed return was never opened in this process; editing one
    /// part keeps it dated, by the new date.
    #[test]
    fn an_amendment_keeps_its_filed_sale_date() {
        setup_taxpayer_filing(&["1606"]);
        let dated = type_parts("1606", &open("1606", 1)["draft"], &SALE);
        let id = stored_id(&save("1606", &dated));
        // File it (the stored status), then forget this session.
        raw_exec(
            "UPDATE form_drafts SET status = 'Submitted', data_json = json_set(data_json, '$.status', 'Submitted') WHERE id = ?1",
            &[&id.to_string()],
        );
        restart();
        let amended = call_async(
            "screen_form_amend",
            vec![TIN.into(), "1606".into(), YEAR.into(), 1.into(), 1.into()],
        )
        .unwrap();
        let draft = amended["draft"].clone();
        assert_eq!(
            draft["trigger_date_entered"], true,
            "seeded from the filed return"
        );
        let edited = type_parts("1606", &draft, &[("/transaction_day", "22")]);
        assert_eq!(edited["trigger_date_entered"], true, "{edited}");
        assert_eq!(edited["transaction_day"], 22);
    }

    /// Round 6, F6: 2552's undated-penalty note follows the return's own
    /// kind: "listing" for a primary offering, "collection" otherwise.
    #[test]
    fn the_2552_penalty_note_follows_the_transaction_kind() {
        let kind = kind_of("2552").unwrap();
        let mut draft = json!({ "status": "Draft", "trigger_date_model": true });
        let note = |draft: &Value| undated_penalty_note(kind, draft, &FilingStatus::Draft);
        draft["transaction"] = json!("primary_offering");
        assert_eq!(
            note(&draft).as_deref(),
            Some("Enter the listing date to compute penalties.")
        );
        for other in ["local_stock_exchange", "secondary_offering", "unspecified"] {
            draft["transaction"] = json!(other);
            assert_eq!(
                note(&draft).as_deref(),
                Some("Enter the collection date to compute penalties."),
                "{other}"
            );
        }
        // An unmarked (legacy) draft computes as before, so no note.
        draft["trigger_date_model"] = json!(false);
        assert_eq!(note(&draft), None);
    }

    /// Round 6, F7: an unrelated save of a flagged legacy row writes its
    /// trigger record back as stored: no `trigger_parts_typed` is added and
    /// the bytes stay the same (profile_baseline aside).
    #[test]
    fn an_unrelated_save_of_a_flagged_legacy_row_keeps_its_bytes() {
        setup_taxpayer_filing(&["1606"]);
        let base = save("1606", &open("1606", 1)["draft"]);
        let id = stored_id(&base);
        // A legacy dated row (round 4's shell): flagged, with no parts
        // field and no model marker, its penalties computed when saved.
        raw_exec(
            "UPDATE form_drafts SET data_json = json_remove(json_set(data_json, '$.trigger_date_entered', json('true')), '$.trigger_date_model') WHERE id = ?1",
            &[&id.to_string()],
        );
        restart();
        save("1606", &open("1606", 1)["draft"]);
        let (_, before) = raw_row(id);
        assert!(!before.contains("trigger_parts_typed"), "{before}");
        assert!(!before.contains("trigger_date_model"), "{before}");
        assert!(before.contains("\"trigger_date_entered\":true"), "{before}");
        assert!(before.contains("computed_penalties"), "{before}");
        restart();
        // Opened and saved with no trigger write (an unrelated save).
        let opened = open("1606", 1);
        save("1606", &opened["draft"]);
        let (_, after) = raw_row(id);
        let strip = |text: &str| {
            let mut value: Value = serde_json::from_str(text).unwrap();
            let object = value.as_object_mut().unwrap();
            object.remove("profile_baseline");
            object.remove("updated_at");
            value
        };
        assert!(!after.contains("trigger_parts_typed"), "{after}");
        assert_eq!(strip(&after), strip(&before));
    }

    /// Round 6, F8: a stored row with no typed parts clears an earlier seed
    /// for the same draft, so a stale seed cannot date it.
    #[test]
    fn a_row_without_parts_clears_a_stale_seed() {
        setup_taxpayer_filing(&["1606"]);
        let kind = kind_of("1606").unwrap();
        let draft = open("1606", 1)["draft"].clone();
        let id = draft_key(kind, &draft).unwrap();
        SEEDED_PARTS.with(|map| {
            map.borrow_mut().insert(
                id.clone(),
                BTreeMap::from([("transaction_day".to_string(), json!(1))]),
            )
        });
        seed_typed_parts(kind, &draft);
        assert!(SEEDED_PARTS.with(|map| !map.borrow().contains_key(&id)));
    }

    /// Round 5, item 13: a form whose answer opens nothing (entry-numbered)
    /// records no offer.
    #[test]
    fn an_answer_that_opens_nothing_records_no_offer() {
        for code in NUMBERED_FORMS {
            setup_taxpayer_filing(&[code]);
            let parts: Map<String, Value> = sample_period_parts(kind_of(code).unwrap())
                .into_iter()
                .map(|(key, part)| {
                    let value = match part {
                        PeriodPart::Year => json!("2026"),
                        PeriodPart::Month => json!("09"),
                        PeriodPart::Day => json!("14"),
                        PeriodPart::Date => json!("09/14/2026"),
                        PeriodPart::YearEndMonth => json!("12"),
                        PeriodPart::Quarter(n) => json!((n == 3).to_string()),
                    };
                    (key, value)
                })
                .collect();
            let answer = sample_period(TIN, code, Value::Object(parts));
            assert!(answer["opens"].is_null(), "{code}: {}", answer["opens"]);
            let sample = answer["sample"]["draft"]["created_at"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            assert!(
                !issued_offers()
                    .iter()
                    .any(|((_, _, created), _, _)| *created == sample),
                "{code}: no offer for this sample"
            );
        }
    }

    /// Round 5, item 20: a sample period is complete only when it holds
    /// every trigger part its period parts mark, so a day typed for a
    /// form's sample is a whole date. Fails if a form gains a Day part its
    /// completion ignores (a Quarterly form with a Day part, say).
    #[test]
    fn a_complete_sample_period_holds_every_trigger_part_it_marks() {
        let value = |part: &PeriodPart| match part {
            PeriodPart::Year => json!("2026"),
            PeriodPart::Month => json!("09"),
            PeriodPart::Day => json!("14"),
            PeriodPart::Date => json!("09/14/2026"),
            PeriodPart::YearEndMonth => json!("12"),
            PeriodPart::Quarter(n) => json!((*n == 3).to_string()),
        };
        let mut checked = 0;
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let parts = sample_period_parts(kind);
            let quarterly = matches!(
                bir_core::forms::find_form(code).map(|form| form.frequency.clone()),
                Some(FilingFrequency::Quarterly)
            );
            let given = identity_trigger_fields(kind);
            for (key, part) in &parts {
                let fields = trigger_fields_of_box(kind, key);
                if fields.is_empty() || matches!(part, PeriodPart::Quarter(_)) {
                    continue;
                }
                let day = matches!(part, PeriodPart::Day | PeriodPart::Date);
                assert!(
                    !(quarterly && day),
                    "{code}: a Quarterly form has a trigger Day part {key}"
                );
                // A monthly form's day that is not its identity may be left
                // out (the period is the month): the return then stays
                // undated, and only a typed day dates it (tested above).
                if day && !fields.iter().all(|field| given.contains(field)) {
                    continue;
                }
                let typed: Map<String, Value> = parts
                    .iter()
                    .filter(|(other, _)| other != key)
                    .map(|(other, other_part)| (other.clone(), value(other_part)))
                    .collect();
                let read = read_typed_period(code, &parts, &typed);
                assert!(
                    complete_period(kind, &parts, &read).is_none(),
                    "{code}: the period completes without its trigger part {key}"
                );
                checked += 1;
            }
        }
        assert!(checked > 0);
    }

    /// Round 5, item 11: the screen's worker thread computes on the pinned
    /// penalty clock.
    #[test]
    fn the_worker_thread_sees_the_pinned_clock() {
        let pinned = chrono::NaiveDate::from_ymd_opt(2001, 2, 3).unwrap();
        let seen = bir_core::forms::penalty_items::with_clock(pinned, || {
            on_large_stack(bir_core::forms::penalty_items::today).unwrap()
        });
        assert_eq!(seen, pinned);
    }

    /// Round 5, item 3: an undated 1606 Draft computes no penalties, keeps
    /// no penalty due date, and its penalty boxes say what they wait for;
    /// once its sale date is typed it computes them.
    #[test]
    fn an_undated_1606_shows_why_it_has_no_penalties() {
        setup_taxpayer_filing(&["1606"]);
        let opened = open("1606", 1);
        let draft = &opened["draft"];
        assert_eq!(
            draft["trigger_date_model"], true,
            "a new page draft is marked"
        );
        assert!(draft["penalty_due_date"].is_null(), "{draft}");
        assert!(draft["computed_penalties"].is_null(), "{draft}");
        let note = "Enter the sale date to compute penalties.";
        let groups = opened["penalties"].as_array().unwrap();
        assert!(!groups.is_empty());
        for key in groups[0]["keys"].as_array().unwrap() {
            assert_eq!(opened["needs"][key.as_str().unwrap()], note, "{key}");
        }
        let dated = type_parts("1606", draft, &SALE);
        assert!(!dated["computed_penalties"].is_null(), "dated: computed");
    }

    /// Round 5: opening a legacy draft (one stored before these fields) does
    /// not change its stored bytes.
    #[test]
    fn opening_a_legacy_draft_keeps_its_bytes() {
        setup_taxpayer_filing(&["1706"]);
        let saved = save("1706", &open("1706", 1)["draft"]);
        let id = stored_id(&saved);
        let (_, before) = raw_row(id);
        assert!(!before.contains("trigger_parts_typed"));
        restart();
        open("1706", 1);
        assert_eq!(raw_row(id).1, before);
    }

    fn block_on<F: Future>(future: F) -> F::Output {
        let mut future = pin!(future);
        let mut context = Context::from_waker(Waker::noop());
        loop {
            if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
                return output;
            }
        }
    }

    fn args(values: Vec<HostValue>) -> HostArguments {
        HostArguments::new(values)
    }

    fn call(name: &str, values: Vec<HostValue>) -> Result<Value, HostError> {
        module()
            .call(name, &args(values))
            .map(|value| to_json(&value))
    }

    fn call_async(name: &str, values: Vec<HostValue>) -> Result<Value, HostError> {
        let future = module().begin(name, &args(values))?;
        block_on(future).map(|value| to_json(&value))
    }

    fn open(code: &str, period: i64) -> Value {
        call_async(
            "screen_form_open",
            vec![TIN.into(), code.into(), YEAR.into(), period.into()],
        )
        .unwrap_or_else(|error| panic!("{code} opens: {error}"))
    }

    fn fill(code: &str, draft: &Value, edits: Value) -> Value {
        call(
            "screen_form_fill",
            vec![code.into(), json(draft.clone()), json(edits)],
        )
        .unwrap_or_else(|error| panic!("{code} fills: {error}"))
    }

    fn remove_row(code: &str, draft: &Value, row_keys: &[&str]) -> Value {
        call(
            "screen_form_remove_row",
            vec![
                code.into(),
                json(draft.clone()),
                HostValue::Array(row_keys.iter().map(|key| (*key).into()).collect()),
            ],
        )
        .unwrap_or_else(|error| panic!("{code} removes a row: {error}"))
    }

    fn save(code: &str, draft: &Value) -> Value {
        call("screen_form_save", vec![code.into(), json(draft.clone())])
            .unwrap_or_else(|error| panic!("{code} saves: {error}"))
    }

    fn amount(values: &Value, key: &str) -> f64 {
        agent::parse_amount(values[key].as_str().unwrap_or_default())
            .unwrap_or_else(|| panic!("{key} is an amount: {:?}", values[key]))
    }

    fn assert_error_keys_on_screen(code: &str, errors: &Value) {
        let on_screen = schema_keys(code);
        for error in errors.as_array().expect("errors array") {
            for key in error["keys"].as_array().expect("keys array") {
                let key = key.as_str().expect("key string");
                assert!(
                    on_screen.contains(key),
                    "{code}: error key {key} is not in the schema"
                );
            }
        }
    }

    /// The key of the box bound to draft path `path` on `code`'s page.
    fn key_bound_to(code: &str, path: &str) -> String {
        let kind = kind_of(code).unwrap();
        kind.definition()
            .bindings
            .keys()
            .find(|key| bound_paths(kind.definition(), key) == [path])
            .unwrap_or_else(|| panic!("{code}: no box bound to {path}"))
            .clone()
    }

    /// The trigger date of the stored return `id`, as Home and the
    /// Calendar read it.
    fn stored_trigger(id: i64) -> Option<chrono::NaiveDate> {
        with_database(|db| {
            db.draft_event_trigger(id)
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap()
        .map(|trigger| trigger.date)
    }

    fn stored_id(saved: &Value) -> i64 {
        saved["draft"]["id"]
            .as_i64()
            .unwrap_or_else(|| panic!("saved has an id: {saved}"))
    }

    /// D8c review F1: a form whose constructor pre-fills its trigger date
    /// (the excise returns and 1600WP: today or the month's end; 1706:
    /// today or January 1; 2552: the date its slot names), opened and saved
    /// untouched, holds no trigger date: it gets no dated row and stays in
    /// Home's "no date yet" list. Typing the date on the page makes it dated.
    #[test]
    fn a_prefilled_trigger_date_counts_only_once_the_filer_types_it() {
        setup();
        for (code, period, fields, typed) in [
            (
                "2200A",
                9,
                ["/month", "/day", "/year"],
                ["09", "14", "2026"],
            ),
            (
                "2200AN",
                9,
                ["/month", "/day", "/year"],
                ["09", "14", "2026"],
            ),
            (
                "2200M",
                9,
                ["/month", "/day", "/year"],
                ["09", "14", "2026"],
            ),
            (
                "2200P",
                9,
                ["/month", "/day", "/year"],
                ["09", "14", "2026"],
            ),
            (
                "2200S",
                9,
                ["/month", "/day", "/year"],
                ["09", "14", "2026"],
            ),
            (
                "2200T",
                9,
                ["/month", "/day", "/year"],
                ["09", "14", "2026"],
            ),
            (
                "1600WP",
                9,
                ["/month", "/day", "/year"],
                ["09", "14", "2026"],
            ),
            (
                "1606",
                1,
                [
                    "/transaction_month",
                    "/transaction_day",
                    "/transaction_year",
                ],
                ["09", "14", "2026"],
            ),
            (
                "1706",
                1,
                [
                    "/transaction_month",
                    "/transaction_day",
                    "/transaction_year",
                ],
                ["09", "14", "2026"],
            ),
            (
                "2552",
                1,
                [
                    "/transaction_month",
                    "/transaction_day",
                    "/transaction_year",
                ],
                ["09", "14", "2026"],
            ),
        ] {
            let opened = open(code, period);
            let mut draft = opened["draft"].clone();
            if code == "2552" {
                // Item 11 picks 2552's rule; without it no date counts.
                draft["transaction"] = json!("local_stock_exchange");
            }
            let untouched = save(code, &draft);
            let id = stored_id(&untouched);
            assert_eq!(stored_trigger(id), None, "{code}: untouched is undated");
            assert!(
                untouched["draft"].get("trigger_date_entered").is_none(),
                "{code}: no marker stored on an untouched return"
            );
            // Each date box the page lets the filer type. A box that picks
            // which return this is (the period's month and year of the
            // excise returns and 1600WP) is refused as on the page; the day
            // is the filer's.
            let mut filled = untouched.clone();
            let mut accepted = Vec::new();
            for (path, value) in fields.iter().zip(typed) {
                let key = key_bound_to(code, path);
                let next = fill(code, &filled["draft"], json!({ key.clone(): value }));
                match next["rejected"].get(&key) {
                    None => {
                        accepted.push(*path);
                        filled = next;
                    }
                    Some(reason) => assert!(
                        reason
                            .as_str()
                            .unwrap()
                            .contains("picks which return this is"),
                        "{code}: {key} refused: {reason}"
                    ),
                }
            }
            let dated = if accepted.iter().any(|path| path.ends_with("day")) {
                assert_eq!(filled["draft"]["trigger_date_entered"], true, "{code}");
                save(code, &filled["draft"])
            } else {
                // The whole date picks which return this is (2200AN, 2200S,
                // 2552: their stored key is the date): the filer types it
                // for a Form library sample, which saves as its return.
                assert!(accepted.is_empty(), "{code}: {accepted:?}");
                // August: September already has its return (one per month).
                let answer = sample_period(TIN, code, typed_parts(code, 2026, 8, 14, 1));
                let mut sample = answer["sample"]["draft"].clone();
                assert_eq!(sample["trigger_date_entered"], true, "{code} sample");
                if code == "2552" {
                    sample["transaction"] = json!("local_stock_exchange");
                }
                save(code, &sample)
            };
            let held = &dated["draft"];
            let part = |path: &str| held[path.trim_start_matches('/')].as_u64().unwrap() as u32;
            assert_eq!(part(fields[1]), 14, "{code}: the typed day");
            assert_eq!(
                stored_trigger(stored_id(&dated)),
                chrono::NaiveDate::from_ymd_opt(part(fields[2]) as i32, part(fields[0]), 14),
                "{code}: the typed date is the trigger"
            );
        }
    }

    /// A taxpayer (the dashboard feeds list taxpayers, not bare profiles)
    /// filing `codes` in 2026, at the test TIN.
    fn setup_taxpayer_filing(codes: &[&str]) {
        use_ephemeral_database();
        clear_trigger_records();
        with_database(|db| {
            db.create_taxpayer(bir_core::tax_profile::NewTaxpayer {
                tin_root: "123456788".into(),
                name: "Example Trading Corp".into(),
                taxpayer_type: bir_core::profile::TaxpayerType::Corporation,
                birth_date: None,
                head_office: bir_core::tax_profile::BranchFacts {
                    rdo_code: "040".into(),
                    registered_address: "1 Example Street, Pasig".into(),
                    zip_code: "1600".into(),
                    phone: "0280000000".into(),
                    email: "office@example.com".into(),
                },
            })
            .map_err(|error| HostError::new(error.to_string()))?;
            db.set_yearly_forms(TIN, 2026, codes)
                .map_err(|error| HostError::new(error.to_string()))?;
            Ok(())
        })
        .unwrap();
    }

    /// The monthly forms whose constructor pre-fills the trigger date.
    const MONTHLY_PREFILLED: [&str; 7] = [
        "2200A", "2200AN", "2200M", "2200P", "2200S", "2200T", "1600WP",
    ];

    /// A sample period of `code` typed with month 09 and year 2026, and the
    /// day too when `day` is given.
    fn typed_month(code: &str, day: Option<&str>) -> Value {
        let mut parts = Map::new();
        for (key, part) in sample_period_parts(kind_of(code).unwrap()) {
            match part {
                PeriodPart::Year => parts.insert(key, json!("2026")),
                PeriodPart::Month => parts.insert(key, json!("09")),
                PeriodPart::Day => day.and_then(|day| parts.insert(key, json!(day))),
                PeriodPart::Date => {
                    day.and_then(|day| parts.insert(key, json!(format!("09/{day}/2026"))))
                }
                other => panic!("{code}: unexpected period part {other:?}"),
            };
        }
        Value::Object(parts)
    }

    /// Open what a sample answer's `opens` names, as the page's Start a
    /// return does.
    fn open_from(code: &str, opens: &Value) -> Value {
        call_async(
            "screen_form_open",
            vec![
                TIN.into(),
                code.into(),
                opens["year"].as_i64().unwrap().into(),
                opens["period"].as_i64().unwrap().into(),
                json(opens["key"].clone()),
                json(opens["new_key"].clone()),
                json(opens["new_key_from"].clone()),
            ],
        )
        .unwrap_or_else(|error| panic!("{code} opens from {opens}: {error}"))
    }

    fn assert_undated_and_listed(code: &str, id: i64) {
        assert_eq!(stored_trigger(id), None, "{code}: undated");
        let rows = call(
            "deadlines_between",
            vec!["2026-01-01".into(), "2027-12-31".into()],
        )
        .unwrap();
        assert!(
            rows.as_array()
                .unwrap()
                .iter()
                .all(|r| r["form_code"] != code),
            "{code}: no dated row"
        );
        let listed = call("as_needed_forms", vec![2026_i64.into()]).unwrap();
        assert_eq!(listed[0]["form_code"], code);
        assert!(
            listed[0]["undated"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["draft_id"] == id),
            "{code}: listed undated"
        );
    }

    /// Rounds 2 and 3, items 1 and 2: a monthly form's sample period is
    /// complete with month and year alone; its day is then the
    /// constructor's, so the return is undated, whether the sample is saved
    /// or Start a return opens the answer's `opens` (whose `new_key` names
    /// no untyped day). Also: a `new_key` with a day the client sends
    /// alone dates nothing, and one the host offered from a typed day does.
    #[test]
    fn a_month_and_year_sample_period_does_not_date_a_prefilled_return() {
        for code in MONTHLY_PREFILLED {
            // The sample saved.
            setup_taxpayer_filing(&[code]);
            let answer = sample_period(TIN, code, typed_month(code, None));
            if ["2200AN", "2200S"].contains(&code) {
                // Round 5, item 20: the date is these returns' identity, so
                // the period needs the day; month and year alone are not a
                // complete period (was: complete, with no day key offered).
                assert_eq!(answer["complete"], false, "{code}: the day is needed");
            } else {
                assert_eq!(
                    answer["complete"], true,
                    "{code}: month and year complete it"
                );
            }
            if answer["complete"] == false {
                // A day key the client sends alone, as for the others below.
                setup_taxpayer_filing(&[code]);
                let opened = call_async(
                    "screen_form_open",
                    vec![
                        TIN.into(),
                        code.into(),
                        YEAR.into(),
                        9.into(),
                        HostValue::Null,
                        930.into(),
                    ],
                )
                .unwrap();
                assert!(
                    opened["draft"].get("trigger_date_entered").is_none(),
                    "{code}"
                );
                let crafted = save(code, &opened["draft"]);
                assert_undated_and_listed(code, stored_id(&crafted));
                continue;
            }
            let sample = answer["sample"]["draft"].clone();
            assert!(
                sample.get("trigger_date_entered").is_none(),
                "{code}: {sample}"
            );
            let saved = save(code, &sample);
            assert_undated_and_listed(code, saved["id"].as_i64().unwrap());

            // Start a return from the same answer.
            setup_taxpayer_filing(&[code]);
            let answer = sample_period(TIN, code, typed_month(code, None));
            let new_key = &answer["opens"]["new_key"];
            assert!(
                new_key.as_i64().is_none_or(|key| key < 101),
                "{code}: no untyped day in new_key: {new_key}"
            );
            let opened = open_from(code, &answer["opens"]);
            let started = save(code, &opened["draft"]);
            assert_undated_and_listed(code, stored_id(&started));

            // A day key the client sends alone.
            setup_taxpayer_filing(&[code]);
            let opened = call_async(
                "screen_form_open",
                vec![
                    TIN.into(),
                    code.into(),
                    YEAR.into(),
                    9.into(),
                    HostValue::Null,
                    930.into(),
                ],
            )
            .unwrap();
            assert!(
                opened["draft"].get("trigger_date_entered").is_none(),
                "{code}"
            );
            let crafted = save(code, &opened["draft"]);
            assert_undated_and_listed(code, stored_id(&crafted));
        }
        // A day the filer typed: the key the host offers dates the return.
        for code in ["2200AN", "2200S"] {
            setup_taxpayer_filing(&[code]);
            let answer = sample_period(TIN, code, typed_month(code, Some("14")));
            assert_eq!(answer["opens"]["new_key"], 914, "{code}");
            let opened = open_from(code, &answer["opens"]);
            let dated = save(code, &opened["draft"]);
            assert_eq!(
                stored_trigger(stored_id(&dated)),
                chrono::NaiveDate::from_ymd_opt(2026, 9, 14),
                "{code}"
            );
        }
    }

    /// Round 3, item 6: a date typed on a never-saved sample does not date
    /// a different draft that happens to hold the same date (the record is
    /// per draft, by its own `created_at`).
    #[test]
    fn a_sample_s_typed_date_does_not_date_the_real_return() {
        setup_taxpayer_filing(&["2200A"]);
        // September 2026 is past, so a new return pre-fills the month's
        // last day; the sample types that same day.
        let answer = sample_period(TIN, "2200A", typed_month("2200A", Some("30")));
        assert_eq!(answer["sample"]["draft"]["trigger_date_entered"], true);
        let opened = open("2200A", 9);
        assert_eq!(opened["draft"]["day"], 30, "the same date, untyped");
        let saved = save("2200A", &opened["draft"]);
        assert_undated_and_listed("2200A", stored_id(&saved));
    }

    /// Round 3, item 3, as round 4 item 2 states it: no route dates an
    /// untyped Draft. A crafted flag is never stored through queue or
    /// cancel. While queued, the return IS dated, by the documented rule:
    /// queueing files the printed date, so it is the filer's date. Once the
    /// queue is cancelled it is an untyped Draft again, and undated.
    #[test]
    fn a_crafted_flag_through_queue_and_cancel_dates_nothing() {
        setup_taxpayer_filing(&["1600WP"]);
        let mut draft = open("1600WP", 9)["draft"].clone();
        draft["taxes_withheld"] = json!(false);
        draft["agent_category"] = json!("private");
        let saved = save("1600WP", &draft);
        let id = stored_id(&saved);
        assert_eq!(stored_trigger(id), None, "a Draft before the queue");
        let mut crafted = saved["draft"].clone();
        crafted["trigger_date_entered"] = json!(true);
        call("screen_form_queue", vec!["1600WP".into(), json(crafted)])
            .unwrap_or_else(|error| panic!("queues: {error}"));
        let (_, queued_json) = raw_row(id);
        assert!(
            !queued_json.contains("trigger_date_entered"),
            "{queued_json}"
        );
        // Queued: dated by the date it files (the pre-filled one, which the
        // queue now prints), not by any flag.
        let printed = chrono::NaiveDate::from_ymd_opt(
            saved["draft"]["year"].as_i64().unwrap() as i32,
            saved["draft"]["month"].as_u64().unwrap() as u32,
            saved["draft"]["day"].as_u64().unwrap() as u32,
        );
        let queued_value: Value = serde_json::from_str(&queued_json).unwrap();
        assert_eq!(queued_value["status"], "Queued");
        assert_eq!(
            stored_trigger(id),
            printed,
            "queued: dated by its printed date"
        );
        let mut queued: Value = serde_json::from_str(&queued_json).unwrap();
        queued["trigger_date_entered"] = json!(true);
        call(
            "screen_form_cancel_queue",
            vec!["1600WP".into(), json(queued)],
        )
        .unwrap_or_else(|error| panic!("cancels: {error}"));
        let (_, cancelled) = raw_row(id);
        assert!(!cancelled.contains("trigger_date_entered"), "{cancelled}");
        assert_eq!(stored_trigger(id), None, "a Draft again, undated");
    }

    /// Round 4, item 7 (round 5, item 16): a 1606 Draft stored before P4-3
    /// opens with the notice saying how to put it on the calendar, and
    /// opening it leaves its stored bytes as they are. The fixture is real
    /// pre-P4-3 bytes: a one-off run at 1cfb561b (before b6a03629) built
    /// `Form1606Draft::new_from_profile` for this test's taxpayer (2026,
    /// entry 1), saved it with `save_queueable_draft`, and printed the
    /// stored `data_json`, committed verbatim. Once its sale date is typed
    /// in full the notice is gone.
    #[test]
    fn a_pre_p43_1606_draft_opens_with_the_sale_date_notice() {
        const FIXTURE: &str =
            include_str!("screen_form_module/tests/fixtures/p43_stored_1606.json");
        setup_taxpayer_filing(&["1606"]);
        let id = stored_id(&save("1606", &open("1606", 1)["draft"]));
        assert_eq!(id, 1);
        raw_exec(
            "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
            &[FIXTURE, &id.to_string()],
        );
        let opened = call_async(
            "screen_form_open",
            vec![TIN.into(), "1606".into(), YEAR.into(), 1.into(), 1.into()],
        )
        .unwrap();
        assert_eq!(opened["draft"]["id"], 1);
        let notices: Vec<&Value> = opened["errors"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|error| error["message"] == UNDATED_SALE_NOTICE)
            .collect();
        assert_eq!(notices.len(), 1, "{}", opened["errors"]);
        assert_eq!(
            notices[0]["message"],
            "Enter the sale date to put this return on the calendar."
        );
        assert_eq!(raw_row(id).1, FIXTURE, "the stored bytes are unchanged");
        let mut draft = opened["draft"].clone();
        for (path, value) in [
            ("/transaction_month", "09"),
            ("/transaction_day", "18"),
            ("/transaction_year", "2026"),
        ] {
            draft =
                fill("1606", &draft, json!({ key_bound_to("1606", path): value }))["draft"].clone();
        }
        let filled = fill("1606", &draft, json!({}));
        assert!(
            filled["draft"].get("trigger_date_entered") == Some(&json!(true)),
            "the sale date is entered"
        );
        let validated = call_async(
            "screen_form_validate",
            vec!["1606".into(), json(filled["draft"].clone())],
        )
        .unwrap();
        assert!(
            validated["errors"]
                .as_array()
                .unwrap()
                .iter()
                .all(|error| error["message"] != UNDATED_SALE_NOTICE),
            "no notice once dated"
        );
    }

    /// Round 4, item 1: a date part left as the constructor pre-filled it
    /// does not count. For every pre-filled form: where the page lets the
    /// filer type more than one part (1606, 1706), typing any one part alone
    /// leaves the return undated and typing every part dates it. Where the
    /// month and year are the return's own (the excise returns and 1600WP:
    /// locked, the period it was opened for), the day is the one typeable
    /// part and dates it. Where the whole date is the return's own (2200AN,
    /// 2200S, 2552), no part is typeable on a stored return and it stays
    /// undated (a Form library sample is the route, tested above).
    #[test]
    fn partial_typing_does_not_date_a_prefilled_return() {
        use bir_core::forms::event_trigger::{PREFILLED_TRIGGER_FORMS, trigger_paths};
        let typed_value = |field: &str| {
            if field.ends_with("month") {
                "09"
            } else if field.ends_with("day") {
                "18"
            } else {
                "2026"
            }
        };
        for code in PREFILLED_TRIGGER_FORMS {
            setup_taxpayer_filing(&[code]);
            let kind = kind_of(code).unwrap();
            let monthly = schema_entry(code).is_some_and(|form| form["freq"] == "Monthly");
            let mut base = open(code, if monthly { 9 } else { 1 })["draft"].clone();
            if *code == "2552" {
                base["transaction"] = json!("local_stock_exchange");
            }
            let base = save(code, &base)["draft"].clone();
            let given = identity_trigger_fields(kind);
            let free: Vec<&str> = trigger_paths(code)
                .iter()
                .copied()
                .filter(|field| !given.contains(field))
                .collect();
            let fill_one = |draft: &Value, field: &str| {
                let key = key_bound_to(code, &format!("/{field}"));
                fill(code, draft, json!({ key: typed_value(field) }))
            };
            match free.len() {
                0 => {
                    for field in trigger_paths(code) {
                        let filled = fill_one(&base, field);
                        assert!(
                            !filled["rejected"].as_object().unwrap().is_empty(),
                            "{code}: {field} is the return's own"
                        );
                        let saved = save(code, &filled["draft"]);
                        assert_eq!(stored_trigger(stored_id(&saved)), None, "{code}");
                    }
                }
                1 => {
                    let filled = fill_one(&base, free[0]);
                    let saved = save(code, &filled["draft"]);
                    assert!(
                        stored_trigger(stored_id(&saved)).is_some(),
                        "{code}: the day completes the period's date"
                    );
                }
                _ => {
                    for field in &free {
                        TYPED_PARTS.with(|parts| parts.borrow_mut().clear());
                        SEEDED_PARTS.with(|seeded| seeded.borrow_mut().clear());
                        let filled = fill_one(&base, field);
                        assert!(
                            filled["draft"].get("trigger_date_entered").is_none(),
                            "{code} {field}"
                        );
                        let saved = save(code, &filled["draft"]);
                        assert_eq!(
                            stored_trigger(stored_id(&saved)),
                            None,
                            "{code}: {field} alone does not date it"
                        );
                    }
                    let mut draft = base.clone();
                    for field in &free {
                        draft = fill_one(&draft, field)["draft"].clone();
                    }
                    let saved = save(code, &draft);
                    assert_eq!(
                        stored_trigger(stored_id(&saved)),
                        chrono::NaiveDate::from_ymd_opt(2026, 9, 18),
                        "{code}: every part typed dates it"
                    );
                }
            }
        }
    }

    /// Round 4, items 4 and 6: a day key the host offered is tied to the
    /// sample it was offered for and is consumed by the open it dates; a
    /// second open, or one naming another sample, writes no date. A key the
    /// client sends for a form with a trigger date writes no date either.
    #[test]
    fn an_offered_day_key_dates_one_open_of_its_own_sample() {
        setup_taxpayer_filing(&["2200AN"]);
        let answer = sample_period(TIN, "2200AN", typed_month("2200AN", Some("14")));
        let opens = answer["opens"].clone();
        assert_eq!(opens["new_key"], 914);
        assert!(opens["new_key_from"].is_string());
        // Another sample (its own created_at) cannot use the offer.
        let other = sample_period(TIN, "2200AN", typed_month("2200AN", Some("15")));
        let mut forged = opens.clone();
        forged["new_key_from"] = other["opens"]["new_key_from"].clone();
        let opened = open_from("2200AN", &forged);
        assert!(opened["draft"].get("trigger_date_entered").is_none());
        assert_ne!(
            opened["draft"]["day"], 14,
            "no date written for a key not offered"
        );
        // The offered open dates it, once.
        let first = open_from("2200AN", &opens);
        assert_eq!(first["draft"]["trigger_date_entered"], true);
        let again = open_from("2200AN", &opens);
        assert!(
            again["draft"].get("trigger_date_entered").is_none(),
            "consumed"
        );
    }

    /// Round 4, item 5: a day reaches the sample only from a period part
    /// the form has; a request carrying a day under any other key issues no
    /// day key.
    #[test]
    fn a_day_outside_the_period_parts_issues_no_day_key() {
        setup_taxpayer_filing(&["2200AN"]);
        let mut parts = typed_month("2200AN", None);
        parts["frm2200ANv2018:txtNotAPeriodPart"] = json!("14");
        let answer = sample_period(TIN, "2200AN", parts);
        assert!(
            answer["opens"]["new_key"]
                .as_i64()
                .is_none_or(|key| key < 101),
            "{}",
            answer["opens"]
        );
        assert!(answer["opens"]["new_key_from"].is_null());
    }

    /// Round 4, item 6: a client key for 1800 (no offer) writes no donation
    /// date and dates nothing.
    #[test]
    fn a_client_key_writes_no_date_on_a_trigger_form() {
        setup_taxpayer_filing(&["1800"]);
        let opened = call_async(
            "screen_form_open",
            vec![
                TIN.into(),
                "1800".into(),
                2026_i64.into(),
                1.into(),
                HostValue::Null,
                915.into(),
            ],
        )
        .unwrap();
        let draft = &opened["draft"];
        assert_eq!(draft["donation_month"], 0);
        assert_eq!(draft["donation_day"], 0);
        assert!(draft.get("trigger_date_entered").is_none());
        let saved = save("1800", draft);
        assert_eq!(stored_trigger(stored_id(&saved)), None);
    }

    /// Round 2, item 12: `PREFILLED_TRIGGER_FORMS` is kept by hand, so
    /// every as-needed form's new return (this year and an earlier one,
    /// where some constructors date January 1) is built: one that holds a
    /// trigger date nobody typed must be on the list.
    #[test]
    fn every_as_needed_form_that_prefills_its_trigger_date_is_listed() {
        use bir_core::forms::event_trigger::{
            PREFILLED_TRIGGER_FORMS, held_trigger_date, trigger_paths,
        };
        setup();
        let mut checked = 0;
        for code in bir_core::calendar_rules::DeadlineResolver::as_needed_form_codes() {
            if trigger_paths(code).is_empty() || kind_of(code).is_err() {
                continue;
            }
            let monthly = schema_entry(code).is_some_and(|form| form["freq"] == "Monthly");
            for year in [YEAR, YEAR - 1] {
                let opened = call_async(
                    "screen_form_open",
                    vec![
                        TIN.into(),
                        code.into(),
                        year.into(),
                        (if monthly { 9 } else { 1 }).into(),
                    ],
                )
                .unwrap_or_else(|error| panic!("{code} opens: {error}"));
                if held_trigger_date(code, &opened["draft"]).is_some() {
                    assert!(
                        PREFILLED_TRIGGER_FORMS.contains(&code),
                        "{code} pre-fills its trigger date but is not in PREFILLED_TRIGGER_FORMS"
                    );
                }
                checked += 1;
            }
        }
        assert!(checked >= 28, "{checked}");
    }

    /// Round 2, item 11: the flag a client sends is not kept. A crafted
    /// draft marked entered saves without it; a date the page typed keeps
    /// it, and so does the stored flagged date when the return is saved
    /// again unchanged.
    #[test]
    fn a_client_sent_trigger_flag_is_not_trusted() {
        setup_taxpayer_filing(&["1600WP"]);
        let opened = open("1600WP", 9);
        let mut crafted = opened["draft"].clone();
        crafted["trigger_date_entered"] = json!(true);
        let saved = save("1600WP", &crafted);
        assert!(saved["draft"].get("trigger_date_entered").is_none());
        assert_eq!(stored_trigger(stored_id(&saved)), None);

        let day = key_bound_to("1600WP", "/day");
        let filled = fill("1600WP", &saved["draft"], json!({ day: "14" }));
        let dated = save("1600WP", &filled["draft"]);
        let id = stored_id(&dated);
        assert_eq!(
            stored_trigger(id),
            chrono::NaiveDate::from_ymd_opt(2026, 9, 14)
        );
        // Opened again (in a fresh session) and saved as it stands: the
        // stored flag stays.
        restart();
        let reopened = open("1600WP", 9);
        let again = save("1600WP", &reopened["draft"]);
        assert_eq!(again["draft"]["trigger_date_entered"], true);
        assert_eq!(
            stored_trigger(stored_id(&again)),
            chrono::NaiveDate::from_ymd_opt(2026, 9, 14)
        );
        // A crafted day change does not carry the stored flag along.
        let mut moved = again["draft"].clone();
        moved["day"] = json!(21);
        let moved = save("1600WP", &moved);
        assert!(moved["draft"].get("trigger_date_entered").is_none());
        assert_eq!(stored_trigger(stored_id(&moved)), None);
    }

    #[test]
    fn a_clearance_report_uses_an_unsaved_amendments_original_id() {
        assert_eq!(
            clearance_report_id(&json!({AMENDMENT_MARK: {"id": 42}})),
            Some(42)
        );
        assert_eq!(
            clearance_report_id(&json!({"id": 7, AMENDMENT_MARK: {"id": 42}})),
            Some(7)
        );
    }

    #[test]
    fn declarations_match_the_registered_functions() {
        use_ephemeral_database();
        module().validate().expect("bir module declarations agree");
        let module = module();
        assert!(module.is_async("screen_form_open"));
        assert!(module.is_async("screen_form_validate"));
        assert!(!module.is_async("screen_form_fill"));
    }

    #[test]
    fn schema_overrides_apply_to_labels_items_and_kinds() {
        let form = schema_entry("2551Q").unwrap();
        let field = |k: &str| {
            form["parts"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|p| p["items"].as_array().unwrap())
                .flat_map(|it| it["f"].as_array().cloned().unwrap_or_default())
                .find(|f| f["k"] == k)
                .unwrap()
        };
        assert_eq!(field("frm2551Qv2018:taxTreaty_1")["l"], "Yes");
        assert_eq!(field("frm2551Qv2018:taxTreaty_2")["l"], "No");
        assert_eq!(
            form["parts"][1]["items"][6]["l"],
            "Tax relief under Special Law or Treaty?"
        );
        let overrides: Value =
            serde_json::from_str(include_str!("../../../forms/schema-overrides.json")).unwrap();
        // Every override names a field, a table cell or an item that exists.
        for (code, fixes) in overrides.as_object().unwrap() {
            if code.starts_with('_') {
                continue;
            }
            let keys = schema_keys(code);
            for key in fixes.as_object().unwrap().keys() {
                assert!(
                    key.starts_with("item:")
                        || key.starts_with("table:")
                        || key.starts_with("add:")
                        || key.strip_prefix("move:").is_some_and(|k| keys.contains(k))
                        || key == "layout"
                        || keys.contains(key),
                    "{code}: override {key} names no control"
                );
            }
            // A printed-sheet layout names each control once, and only
            // controls the form has; what it leaves out is kept in the last
            // part, so the form loses nothing.
            if let Some(layout) = fixes.get("layout") {
                let mut seen = BTreeSet::new();
                let named = layout["parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|p| p["items"].as_array().into_iter().flatten())
                    .flat_map(|it| it["k"].as_array().into_iter().flatten())
                    .filter_map(Value::as_str);
                for key in named {
                    assert!(keys.contains(key), "{code}: layout names {key}, no control");
                    assert!(seen.insert(key), "{code}: layout names {key} twice");
                }
                let form = schema().find(|f| f["c"] == code.as_str()).unwrap();
                let built = form["parts"].as_array().unwrap();
                for (i, part) in layout["parts"].as_array().unwrap().iter().enumerate() {
                    // A `keep` part without its own name keeps the extracted one.
                    if !part["n"].is_null() {
                        assert_eq!(built[i]["n"], part["n"], "{code}: layout part {i} moved");
                    }
                    assert!(
                        built[i]["items"]
                            .as_array()
                            .is_some_and(|items| !items.is_empty()),
                        "{code}: layout part {i} came out empty"
                    );
                }
            }
        }
    }

    /// Queue and Cancel queue wake the submission worker, through both the
    /// page verbs and the period verbs, so a queued return is sent now
    /// rather than on the worker's next tick. A refused queue wakes nothing.
    #[test]
    fn queueing_and_cancelling_wake_the_submission_worker() {
        use crate::bir_module::submission_worker_wakes as wakes;
        setup();
        let saved = save("0619E", &open("0619E", 7)["draft"]);
        let start = wakes();
        // A late return queues once its EOPT tier is set (decision 3).
        set_eopt_tier_for_a_late_queue(&saved["draft"]);

        call(
            "screen_form_queue",
            vec!["0619E".into(), json(saved["draft"].clone())],
        )
        .unwrap_or_else(|error| panic!("0619E queues: {}", error.message()));
        assert_eq!(wakes(), start + 1, "screen_form_queue wakes the worker");
        call(
            "screen_form_cancel_queue",
            vec!["0619E".into(), json(open("0619E", 7)["draft"].clone())],
        )
        .unwrap_or_else(|error| panic!("0619E cancels: {}", error.message()));
        assert_eq!(
            wakes(),
            start + 2,
            "screen_form_cancel_queue wakes the worker"
        );

        let period =
            || -> Vec<HostValue> { vec![TIN.into(), "0619E".into(), YEAR.into(), 7i64.into()] };
        call("queue_form_draft", period())
            .unwrap_or_else(|error| panic!("queue_form_draft: {}", error.message()));
        assert_eq!(open("0619E", 7)["status"], "Queued");
        assert_eq!(wakes(), start + 3, "queue_form_draft wakes the worker");
        call("cancel_queued", period())
            .unwrap_or_else(|error| panic!("cancel_queued: {}", error.message()));
        assert_eq!(open("0619E", 7)["status"], "Draft");
        assert_eq!(wakes(), start + 4, "cancel_queued wakes the worker");

        let refused = call(
            "screen_form_queue",
            vec!["1601C".into(), json(open("1601C", 7)["draft"].clone())],
        );
        assert!(refused.is_err());
        assert_eq!(wakes(), start + 4, "a refused queue wakes nothing");
    }

    /// The fixture's July 0619E is late, so Queue refuses it while the
    /// year's EOPT tier is not set (decision 3: the tier sets its penalty
    /// rates), and then while nobody has said whether the taxpayer is a
    /// government withholding agent (the form's category box is required,
    /// and its "Private" is only the page's guess until the filer picks it
    /// or the profile answers). Answer both, and Queue goes on.
    fn set_eopt_tier_for_a_late_queue(draft: &Value) {
        let refused = call(
            "screen_form_queue",
            vec!["0619E".into(), json(draft.clone())],
        )
        .unwrap_err();
        assert!(
            refused.message().contains("EOPT tier is not set"),
            "{}",
            refused.message()
        );
        with_database(|db| {
            db.set_year_facts(
                TIN,
                2026,
                &bir_core::tax_profile::YearFactsPatch {
                    eopt_tier: Some(Some(bir_core::profile::EoptTier::Micro)),
                    ..Default::default()
                },
            )
            .map(|_| ())
            .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        let refused = call(
            "screen_form_queue",
            vec!["0619E".into(), json(draft.clone())],
        )
        .unwrap_err();
        assert!(
            refused
                .message()
                .contains("Government withholding agent is not in the tax profile"),
            "{}",
            refused.message()
        );
        with_database(|db| {
            db.set_year_facts(
                TIN,
                2026,
                &bir_core::tax_profile::YearFactsPatch {
                    is_government_withholding_entity: Some(Some(false)),
                    ..Default::default()
                },
            )
            .map(|_| ())
            .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
    }

    #[test]
    fn screen_form_queue_queues_a_saved_draft_and_refuses_the_rest() {
        setup();
        let unsupported = call(
            "screen_form_queue",
            vec!["2200M".into(), crate::bir_module::json(json!({}))],
        )
        .unwrap_err();
        assert!(
            unsupported
                .message()
                .contains("cannot be queued for submission")
        );

        let opened = open("0619E", 7);
        let unsaved = call(
            "screen_form_queue",
            vec![
                "0619E".into(),
                crate::bir_module::json(opened["draft"].clone()),
            ],
        );
        assert!(unsaved.unwrap_err().message().contains("Save the draft"));
        let saved = save("0619E", &opened["draft"]);
        set_eopt_tier_for_a_late_queue(&saved["draft"]);
        let queued = call(
            "screen_form_queue",
            vec![
                "0619E".into(),
                crate::bir_module::json(saved["draft"].clone()),
            ],
        )
        .unwrap_or_else(|error| panic!("0619E queues: {}", error.message()));
        assert!(queued.as_i64().is_some_and(|id| id > 0));
        let reopened = open("0619E", 7);
        assert_eq!(reopened["status"], "Queued");
        call(
            "screen_form_cancel_queue",
            vec![
                "0619E".into(),
                crate::bir_module::json(reopened["draft"].clone()),
            ],
        )
        .unwrap_or_else(|error| panic!("0619E cancels: {}", error.message()));
        assert_eq!(open("0619E", 7)["status"], "Draft");
        let c = open("1601C", 7);
        let refused = call(
            "screen_form_queue",
            vec!["1601C".into(), crate::bir_module::json(c["draft"].clone())],
        );
        assert!(refused.unwrap_err().message().contains("queue_form_draft"));
    }

    #[test]
    fn the_user_answers_item_13_election_on_2551q() {
        setup();
        let opened = open("2551Q", 3);
        assert!(
            opened["locks"].get("frm2551Qv2018:taxRate1").is_none(),
            "election radios are open"
        );
        let filled = fill(
            "2551Q",
            &opened["draft"],
            json!({"frm2551Qv2018:taxRate": "2"}),
        );
        assert!(
            filled["rejected"].as_object().unwrap().is_empty(),
            "{}",
            filled["rejected"]
        );
        assert_eq!(filled["draft"]["item_13_election"], "eight_percent");
    }

    /// Item 13 is answered once a year, on the initial quarter: with this
    /// TIN's filed Q1 of the year in the app, a later quarter opens with
    /// Q1's answer, its Item 13 boxes in `locks` with why, and a fill of
    /// them is rejected. Q1 still a Draft leaves Item 13 the filer's.
    #[test]
    fn a_filed_q1_locks_item_13_on_a_later_quarter() {
        use bir_core::forms::agent::draft_locks::item_13;
        setup();
        let q1 = fill(
            "2551Q",
            &open("2551Q", 1)["draft"],
            json!({"frm2551Qv2018:taxRate": "2"}),
        );
        assert_eq!(
            q1["draft"]["item_13_election"], "eight_percent",
            "{}",
            q1["rejected"]
        );
        save("2551Q", &q1["draft"]);
        let draft_q1 = open("2551Q", 3);
        for key in item_13::KEYS {
            assert!(draft_q1["locks"].get(key).is_none(), "{key} open");
        }
        store_filed("2551Q", &open("2551Q", 1)["draft"], "Submitted");
        let opened = open("2551Q", 3);
        assert_eq!(opened["draft"]["item_13_election"], "eight_percent");
        for key in item_13::KEYS {
            let lock = opened["locks"][key].as_str().unwrap_or_default();
            assert!(
                lock.starts_with("Set on your filed Q1 return for 2026"),
                "{key}: {lock}"
            );
            assert_eq!(opened["lock_notes"][key], lock, "{key}");
        }
        let filled = fill(
            "2551Q",
            &opened["draft"],
            json!({"frm2551Qv2018:taxRate": "1"}),
        );
        let rejected = filled["rejected"]["frm2551Qv2018:taxRate"]
            .as_str()
            .unwrap_or_default();
        assert!(
            rejected.contains("Set on your filed Q1 return for 2026"),
            "{}",
            filled["rejected"]
        );
        assert_eq!(filled["draft"]["item_13_election"], "eight_percent");
    }

    #[test]
    fn print_finds_date_keyed_drafts_by_their_stored_period() {
        setup();
        for code in ["2000OT", "2200AN", "2200C", "2200S", "2552"] {
            let opened = open(code, 1);
            let saved = save(code, &opened["draft"]);
            assert!(
                saved["stored_period"].as_i64().is_some(),
                "{code} has a stored period"
            );
            assert_eq!(opened["stored_period"], saved["stored_period"], "{code}");
            with_database(|db| {
                let kind = kind_of(code)?;
                print_map(db, kind, &saved["draft"]).map(|_| ())
            })
            .unwrap_or_else(|error| panic!("{code} prints: {}", error.message()));
        }
    }

    #[test]
    fn repeated_occurrences_show_once_and_12a_is_a_dropdown() {
        let fields: Vec<Value> = schema_entry("2551Q").unwrap()["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["items"].as_array().unwrap())
            .flat_map(|it| it["f"].as_array().cloned().unwrap_or_default())
            .collect();
        let kind = |k: &str| fields.iter().find(|f| f["k"] == k).unwrap()["t"].clone();
        assert_eq!(kind("txtEmail#occurrence-1"), "text");
        assert_eq!(kind("txtEmail#occurrence-2"), "hidden");
        let relief = fields
            .iter()
            .find(|f| f["k"] == "frm2551Qv2018:txtTaxReliefSpecify")
            .unwrap();
        assert_eq!(relief["t"], "sel");
        assert_eq!(relief["o"][1]["label"], "International Tax Treaty");
        // The codes are what the draft takes.
        setup();
        let opened = open("2551Q", 3);
        let filled = fill(
            "2551Q",
            &opened["draft"],
            json!({
                "frm2551Qv2018:taxTreaty_1": "true",
                "frm2551Qv2018:taxTreaty_2": "false",
                "frm2551Qv2018:txtTaxReliefSpecify": "2"
            }),
        );
        assert!(
            filled["rejected"].as_object().unwrap().is_empty(),
            "{}",
            filled["rejected"]
        );
        assert_eq!(filled["values"]["frm2551Qv2018:txtTaxReliefSpecify"], "2");
    }

    #[test]
    fn catalog_rdo_labels_preserve_profile_codes_and_locks() {
        setup();
        let opened = open("0619E", 7);
        let key = "frm0619E:txtRDOCode";
        let rows = opened["options"][key].as_array().expect("RDO options");
        let qc = rows.iter().find(|o| o["value"] == "039").unwrap();
        assert!(qc["label"].as_str().unwrap().contains("Quezon City"));
        assert_eq!(opened["values"][key], "039");
        let refused = fill("0619E", &opened["draft"], json!({key: "040"}));
        assert!(refused["rejected"].get(key).is_some());
        assert_eq!(refused["values"][key], "039");
    }

    #[test]
    fn catalog_locations_filter_cascade_and_roundtrip_all_excise_forms() {
        setup();
        for code in ["2200A", "2200AN", "2200C", "2200M", "2200P", "2200S"] {
            let kind = kind_of(code).unwrap();
            let base = if code == "2200C" {
                "/place"
            } else {
                "/place_of_production"
            };
            let key = |member: &str| {
                kind.definition().bindings.iter().find_map(|(k, b)| {
                    matches!(&b.binding, agent::Binding::Text { path, .. } if path == &format!("{base}/{member}"))
                        .then_some(k.clone())
                }).unwrap()
            };
            let (r, p, c) = (key("region"), key("province"), key("city"));
            let opened = open(code, 1);
            assert_eq!(
                opened["options"][&r].as_array().unwrap().len(),
                17,
                "{code}"
            );
            assert_eq!(
                opened["options"][&p],
                json!([]),
                "{code} needs a region first"
            );
            assert_eq!(
                opened["options"][&c],
                json!([]),
                "{code} needs a province first"
            );
            // A batch arrives in lexical key order, which is city first on
            // several forms. The host must apply parents first.
            let region = excise_places_for_test(code);
            let filled = fill(
                code,
                &opened["draft"],
                json!({&r: region.0, &p: region.1, &c: region.2}),
            );
            assert_eq!(filled["rejected"], json!({}), "{code}");
            assert!(
                filled["options"][&c]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|o| o["value"] == region.2),
                "{code}"
            );
            let saved = save(code, &filled["draft"]);
            let reopened = open(code, 1);
            assert_eq!(
                reopened["draft"].pointer(base),
                saved["draft"].pointer(base),
                "{code}"
            );
            assert_eq!(reopened["values"][&r], region.0, "{code}");
            assert_eq!(reopened["values"][&p], region.1, "{code}");
            assert_eq!(reopened["values"][&c], region.2, "{code}");
            // Re-selecting the same parent keeps its descendants.
            let same = fill(code, &reopened["draft"], json!({&r: region.0}));
            assert_eq!(
                same["draft"].pointer(base),
                reopened["draft"].pointer(base),
                "{code}"
            );
            let changed = fill(code, &same["draft"], json!({&p: ""}));
            assert_eq!(
                changed["draft"].pointer(&format!("{base}/city")),
                Some(&json!("")),
                "{code}"
            );
            let changed = fill(code, &same["draft"], json!({&r: ""}));
            assert_eq!(
                changed["draft"].pointer(base),
                Some(&json!({"region": "", "province": "", "city": ""})),
                "{code}"
            );
            assert_eq!(changed["options"][&p], json!([]), "{code}");
            let validated = call_async(
                "screen_form_validate",
                vec![code.into(), json(changed["draft"].clone())],
            )
            .unwrap();
            assert_eq!(validated["options"], changed["options"], "{code}");
        }
    }

    fn excise_places_for_test(code: &str) -> (&'static str, &'static str, &'static str) {
        use bir_core::forms::excise_places;
        let region = excise_places::regions(code)[0].0;
        let province = excise_places::provinces(code, region)[0].0;
        let city = excise_places::cities(code, region, province)[0].0;
        (region, province, city)
    }

    #[test]
    fn catalog_location_parent_changes_leave_the_other_place_intact() {
        setup();
        let opened = open("2200S", 1);
        let (r, p, c) = excise_places_for_test("2200S");
        let filled = fill(
            "2200S",
            &opened["draft"],
            json!({
                "frm2200SoptRegion": r, "frm2200SoptProvince": p, "frm2200SoptCity": c,
                "frm2200SoptRegion1": r, "frm2200SoptProvince1": p, "frm2200SoptCity1": c,
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        let changed = fill(
            "2200S",
            &filled["draft"],
            json!({"frm2200SoptRegion": "020000000"}),
        );
        assert_eq!(
            changed["draft"]["place_of_production"],
            json!({"region": "020000000", "province": "", "city": ""})
        );
        assert_eq!(
            changed["draft"]["place_of_removal"],
            filled["draft"]["place_of_removal"]
        );
        let cleared = fill("2200S", &changed["draft"], json!({"frm2200SoptRegion": ""}));
        save("2200S", &cleared["draft"]);
        assert_eq!(
            open("2200S", 1)["draft"]["place_of_production"],
            cleared["draft"]["place_of_production"]
        );
    }

    #[test]
    fn catalog_atc_and_treaty_choices_store_codes_instead_of_labels() {
        setup();
        for (code, key, chosen) in [
            ("1601FQ", "drpTreatyCode0", "AU"),
            ("1601FQ", "drpATCCode0", "WI330"),
            ("1702Q", "frm1702q:cbATC_2", "IC010_25%"),
            ("1702MX", "frm1702MX:drpPg1I5ATCR2", "IC011"),
            ("1702RT", "frm1702RT:drpPg1I5AtcOther", "IC010"),
        ] {
            let opened = open(code, 1);
            assert!(
                opened["options"][key]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|o| o["value"] == chosen && o["label"] != chosen),
                "{code} {chosen}"
            );
            let mut draft = opened["draft"].clone();
            if code == "1601FQ" {
                // The existing agent definition has no relief-control
                // binding. Exercise catalogs on an already enabled typed
                // schedule, without claiming the fresh-page flow is ported.
                use bir_core::forms::form_1601fq::{Form1601FqDraft, Form1601FqTaxRelief};
                let mut typed: Form1601FqDraft = serde_json::from_value(draft).unwrap();
                typed.set_tax_relief(Some(Form1601FqTaxRelief::InternationalTaxTreaty));
                draft = serde_json::to_value(typed).unwrap();
            }
            let filled = fill(code, &draft, json!({key: chosen}));
            assert_eq!(filled["rejected"], json!({}), "{code}");
            save(code, &filled["draft"]);
            assert_eq!(open(code, 1)["values"][key], chosen, "{code}");
        }
    }

    /// A row containing a live-locked cell cannot be deleted: deletion would
    /// bypass the lock a write to that cell would refuse. 1702EX Schedule 2
    /// rows 2-3 are such rows (the attached schedule owns them).
    #[test]
    fn delete_row_refuses_a_live_locked_cell() {
        setup();
        let opened = open("1702EX", 0);
        let keys = [
            "frm1702EX:txtPg3Pt6S2I2Description",
            "frm1702EX:txtPg3Pt6S2I2LegalBasis",
            "frm1702EX:txtPg3Pt6S2I2Amount",
        ];
        let error = call(
            "screen_form_remove_row",
            vec![
                "1702EX".into(),
                json(opened["draft"].clone()),
                HostValue::Array(keys.iter().map(|key| (*key).into()).collect()),
            ],
        )
        .expect_err("a locked row refuses deletion");
        assert!(
            error
                .to_string()
                .contains("BIR's program keeps this row shut"),
            "{error}"
        );
    }

    /// Deleting a later 2551Q row must not collapse to row zero: the probe is
    /// compared against the same prepared base `apply_screen_edits` writes.
    #[test]
    fn delete_row_2551q_later_row_keeps_row_zero() {
        setup();
        let opened = open("2551Q", 3);
        let filled = fill(
            "2551Q",
            &opened["draft"],
            json!({
                "drpATC1": "1",
                "txtATCAmt1": "1000",
                "drpATC2": "2",
                "txtATCAmt2": "2000",
                "drpATC3": "3",
                "txtATCAmt3": "3000",
            }),
        );
        assert_eq!(filled["rejected"], json!({}), "{filled}");
        let first = filled["draft"]["schedule_1"][0].clone();
        let third = filled["draft"]["schedule_1"][2].clone();
        // A legacy stored draft is not prepared until the first write. Its
        // unknown row fields drop out when the write preparation serializes the
        // current model; if the probe's first blank is already blank in the
        // target row, that normalization alone ties every row and an
        // unprepared comparison picks row zero.
        let mut stale = filled["draft"].clone();
        stale["auto_compute_penalties"] = json!(false);
        for row in stale["schedule_1"].as_array_mut().unwrap() {
            row["legacy_row_payload"] = json!("dropped by the current model");
        }
        stale["schedule_1"][1]["atc"] = json!("");
        stale["schedule_1"][1]["atc_description"] = json!("");
        stale["schedule_1"][1]["tax_rate"] = json!(0.0);
        let removed = remove_row(
            "2551Q",
            &stale,
            &["txtATCRate2", "drpATC2", "txtATCAmt2", "txtATCDue2"],
        );
        let rows = removed["draft"]["schedule_1"].as_array().unwrap();
        assert_eq!(rows.len(), 2, "{removed}");
        assert_eq!(rows[0], first);
        assert_eq!(rows[1], third);
    }

    /// A 2550Q imported through BIR's field map carries raw editor buffers by
    /// stable row id. Deleting a schedule row must forget that row's buffers
    /// too, or validation reports orphan raw bindings and blocks the draft.
    #[test]
    fn delete_row_2550q_imported_xml_forgets_the_rows_raw_state() {
        setup();
        let opened = open("2550Q", 2);
        let filled = fill(
            "2550Q",
            &opened["draft"],
            json!({
                "txtDateCovered30": "04/01/2026",
                "txtDateCovered3To0": "06/30/2026",
                "txtNameWithHoldingAgent30": "Agent One",
                "txtIncomePayment30": "1000",
                "txtDateCovered31": "04/01/2026",
                "txtDateCovered3To1": "06/30/2026",
                "txtNameWithHoldingAgent31": "Agent Two",
                "txtIncomePayment31": "2000",
            }),
        );
        assert_eq!(filled["rejected"], json!({}), "{filled}");
        let source: bir_core::forms::form_2550q::Form2550QDraft =
            serde_json::from_value(filled["draft"].clone()).unwrap();
        let mut fields = source.to_bir_field_map();
        for key in [
            "frm2550qv2024:taxPayerClassification1",
            "frm2550qv2024:taxPayerClassification2",
            "frm2550qv2024:taxPayerClassification4",
        ] {
            fields.insert(key.to_string(), "false".to_string());
        }
        fields.insert(
            "frm2550qv2024:taxPayerClassification3".to_string(),
            "true".to_string(),
        );
        let imported = bir_core::forms::form_2550q::Form2550QDraft::from_bir_field_map(&fields)
            .expect("the row-filled field map imports as XML state");
        let imported_json = serde_json::to_value(&imported).unwrap();
        let first_id = imported_json["schedule_3"][0]["instance_id"]
            .as_str()
            .unwrap()
            .to_string();
        let second_id = imported_json["schedule_3"][1]["instance_id"]
            .as_str()
            .unwrap()
            .to_string();
        let removed = remove_row(
            "2550Q",
            &imported_json,
            &[
                "txtDateCovered30",
                "txtDateCovered3To0",
                "txtNameWithHoldingAgent30",
                "txtIncomePayment30",
                "txtTotalTaxWithHeld30",
            ],
        );
        let rows = removed["draft"]["schedule_3"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{removed}");
        assert_eq!(rows[0]["instance_id"], second_id);
        let raw = serde_json::to_string(&removed["draft"]["raw_editor_state"]).unwrap();
        assert!(!raw.contains(&first_id), "{raw}");
        assert!(raw.contains(&second_id), "{raw}");
    }

    /// Delete row removes the backing object itself in a non-compacting
    /// schedule: the former next row moves up whole, with no hollow slot.
    #[test]
    fn delete_row_2551q_removes_the_row_and_moves_the_next_up() {
        setup();
        let opened = open("2551Q", 3);
        let options = opened["options"]["drpATC1"].as_array().unwrap();
        let first = options.iter().find(|o| o["value"] == "1").unwrap()["value"].clone();
        let second = options.iter().find(|o| o["value"] == "2").unwrap()["value"].clone();
        let filled = fill(
            "2551Q",
            &opened["draft"],
            json!({
                "drpATC1": first,
                "txtATCAmt1": "1000",
                "drpATC2": second,
                "txtATCAmt2": "2000",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        assert_eq!(filled["draft"]["schedule_1"].as_array().unwrap().len(), 2);
        let former_second = filled["draft"]["schedule_1"][1].clone();
        let removed = remove_row(
            "2551Q",
            &filled["draft"],
            &["drpATC1", "txtATCAmt1", "txtATCRate1", "txtATCDue1"],
        );
        let rows = removed["draft"]["schedule_1"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0], former_second);
        assert!(removed["removes"].is_null());

        // The serializer inputs and the print map have the survivor in slot 1; no row data survives in slot 2.
        let typed: bir_core::forms::form_2551q::Form2551QDraft =
            serde_json::from_value(removed["draft"].clone()).unwrap();
        let payload = typed.to_bir_field_map();
        assert_eq!(payload["txtATCAmt1"], "2,000.00");
        // 2551Q's official upload is fixed-width and always writes six control
        // slots. The zero at slot 2 is that control placeholder, not a draft
        // row: no removed or surviving row data is left there.
        assert_eq!(payload["txtATCAmt2"], "0.00");
        let print = typed.to_print_field_map();
        assert_eq!(print["txtATCAmt1"], "2,000.00");
        assert_eq!(print["txtATCAmt2"], "");
    }

    /// The same removal shrinks the backing list for the last row and for
    /// the only row; validation, not a hollow zero row, is what says an empty
    /// 2551Q schedule cannot be filed.
    #[test]
    fn delete_row_2551q_last_and_only_rows_shrink_the_schedule() {
        setup();
        let opened = open("2551Q", 4);
        let options = opened["options"]["drpATC1"].as_array().unwrap();
        let first = options.iter().find(|o| o["value"] == "1").unwrap()["value"].clone();
        let second = options.iter().find(|o| o["value"] == "2").unwrap()["value"].clone();
        let filled = fill(
            "2551Q",
            &opened["draft"],
            json!({
                "drpATC1": first,
                "txtATCAmt1": "1000",
                "drpATC2": second,
                "txtATCAmt2": "2000",
            }),
        );
        let first_row = filled["draft"]["schedule_1"][0].clone();
        let last_keys = ["drpATC2", "txtATCAmt2", "txtATCRate2", "txtATCDue2"];
        let removed_last = remove_row("2551Q", &filled["draft"], &last_keys);
        let rows = removed_last["draft"]["schedule_1"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0], first_row);
        let only_keys = ["drpATC1", "txtATCAmt1", "txtATCRate1", "txtATCDue1"];
        let removed_only = remove_row("2551Q", &removed_last["draft"], &only_keys);
        assert_eq!(removed_only["draft"]["schedule_1"], json!([]));
        assert!(removed_only["removes"].is_null());
    }

    /// Delete row in compacting 1601EQ must not let the old batch's shifted
    /// blank writes erase the survivor's base or withheld amount.
    #[test]
    fn delete_row_1601eq_compacts_without_losing_the_survivor() {
        setup();
        let opened = open("1601EQ", 3);
        let filled = fill(
            "1601EQ",
            &opened["draft"],
            json!({
                "frm1601EQ:optWithheld:Y": "true",
                "frm1601EQ:optCategory:P": "true",
                "frm1601EQ:txtAtcCd1": "WI010",
                "frm1601EQ:txtTaxBase1": "1000",
                "frm1601EQ:txtAtcCd2": "WI020",
                "frm1601EQ:txtTaxBase2": "2000",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        let before = filled["draft"]["schedule"].as_array().unwrap().clone();
        assert_eq!(before.len(), 2, "{filled}");
        let survivor = before[1].clone();
        let removed = remove_row(
            "1601EQ",
            &filled["draft"],
            &[
                "frm1601EQ:txtAtcCd1",
                "frm1601EQ:txtTaxBase1",
                "frm1601EQ:txtTaxRate1",
                "frm1601EQ:txtTaxbeWithHeld1",
            ],
        );
        let rows = removed["draft"]["schedule"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{removed}");
        assert_eq!(rows[0], survivor);
        assert!(removed["removes"].is_null());
    }

    /// A compacting schedule's length-only shrink still names the deleted
    /// last row, not the survivor above it.
    #[test]
    fn delete_row_1601eq_last_row_shrinks_without_touching_the_first() {
        setup();
        let opened = open("1601EQ", 3);
        let filled = fill(
            "1601EQ",
            &opened["draft"],
            json!({
                "frm1601EQ:optWithheld:Y": "true",
                "frm1601EQ:optCategory:P": "true",
                "frm1601EQ:txtAtcCd1": "WI010",
                "frm1601EQ:txtTaxBase1": "1000",
                "frm1601EQ:txtAtcCd2": "WI020",
                "frm1601EQ:txtTaxBase2": "2000",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        let first = filled["draft"]["schedule"][0].clone();
        let removed = remove_row(
            "1601EQ",
            &filled["draft"],
            &[
                "frm1601EQ:txtAtcCd2",
                "frm1601EQ:txtTaxBase2",
                "frm1601EQ:txtTaxRate2",
                "frm1601EQ:txtTaxbeWithHeld2",
            ],
        );
        let rows = removed["draft"]["schedule"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{removed}");
        assert_eq!(rows[0], first);
        assert!(removed["removes"].is_null());
    }

    /// 2550Q's computed and hidden schedule values belong to the row object:
    /// deleting the row above moves them up with their own row.
    #[test]
    fn delete_row_2550q_moves_computed_values_with_their_row() {
        setup();
        let opened = open("2550Q", 2);
        let filled = fill(
            "2550Q",
            &opened["draft"],
            json!({
                "txtDatePurchase10": "04/01/2019",
                "txtSourceCode10": "D",
                "txtDescription10": "Machine One",
                "txtAmountPurchase10": "1200000",
                "txtInputTax10": "120000",
                "txtEstimatedLife10": "60",
                "txtRecognizedLife10": "60",
                "txtDatePurchase11": "04/02/2019",
                "txtSourceCode11": "I",
                "txtDescription11": "Machine Two",
                "txtAmountPurchase11": "2400000",
                "txtInputTax11": "240000",
                "txtEstimatedLife11": "120",
                "txtRecognizedLife11": "120",
            }),
        );
        assert_eq!(filled["rejected"], json!({}), "{filled}");
        let before = filled["draft"]["schedule_1"].as_array().unwrap().clone();
        assert_eq!(before.len(), 2, "{filled}");
        let survivor = before[1].clone();
        assert!(
            survivor["allowable_input_tax_for_period"].as_f64().unwrap() > 0.0,
            "{survivor}"
        );
        let removed = remove_row(
            "2550Q",
            &filled["draft"],
            &[
                "txtDatePurchase10",
                "txtSourceCode10",
                "txtDescription10",
                "txtAmountPurchase10",
                "txtInputTax10",
                "txtEstimatedLife10",
                "txtRecognizedLife10",
                "txtAllowedInputTax10",
                "txtBalanceInputTax10",
            ],
        );
        let rows = removed["draft"]["schedule_1"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{removed}");
        assert_eq!(rows[0], survivor);
        assert!(removed["removes"].is_null());
    }

    #[test]
    fn catalog_2551q_rows_take_an_official_atc_choice() {
        setup();
        let opened = open("2551Q", 3);
        let rows = opened["options"]["drpATC2"].as_array().unwrap();
        assert_eq!(rows.len(), 23);
        for value in ["1", "23"] {
            let row = rows.iter().find(|o| o["value"] == value).unwrap();
            assert!(row["label"].as_str().unwrap().contains("PT010"));
        }
        // A row other than PT010's takes any official ATC, and a blank
        // choice clears it again.
        let other = rows
            .iter()
            .find(|o| !o["label"].as_str().unwrap().contains("PT010"))
            .unwrap();
        let code = other["label"]
            .as_str()
            .unwrap()
            .split(" — ")
            .next()
            .unwrap();
        let filled = fill(
            "2551Q",
            &opened["draft"],
            json!({"drpATC2": other["value"]}),
        );
        assert!(filled["rejected"].get("drpATC2").is_none(), "{filled}");
        assert_eq!(filled["draft"]["schedule_1"][1]["atc"], code);
        let cleared = fill("2551Q", &filled["draft"], json!({"drpATC2": ""}));
        assert!(cleared["rejected"].get("drpATC2").is_none(), "{cleared}");
        assert_eq!(cleared["draft"]["schedule_1"][1]["atc"], "");
    }

    #[test]
    fn form_2551q_entry_check_and_queue_agree_on_amount_limits() {
        setup();
        let opened = open("2551Q", 3);
        let validate = |draft: &Value| {
            call_async(
                "screen_form_validate",
                vec!["2551Q".into(), json(draft.clone())],
            )
            .unwrap()
        };

        // Row 1 (default PT010 @ 3%): 666,666,666.66 (12 chars, with centavos) -> tax due 20,000,000.00 (8 digits)
        // Row 2 (second catalog ATC): 999,999,999,999 (12 chars, 12 integer digits) -> fits 12-digit tax due
        let row2_atc = opened["options"]["drpATC2"]
            .as_array()
            .and_then(|opts| {
                opts.iter().find(|o| {
                    o["value"]
                        .as_str()
                        .is_some_and(|v| !v.is_empty() && v != "0" && v != "1")
                })
            })
            .and_then(|o| o["value"].as_str())
            .unwrap_or("2")
            .to_string();
        let ok = fill(
            "2551Q",
            &opened["draft"],
            json!({
                "txtATCAmt1": "666666666.66",
                "drpATC2": row2_atc,
                "txtATCAmt2": "999999999999",
            }),
        );
        assert!(ok["rejected"].as_object().unwrap().is_empty(), "{ok}");
        let validated = validate(&ok["draft"]);
        let errs = validated["errors"].as_array().unwrap();
        assert!(
            !errs.iter().any(|e| {
                let f = e["field"].as_str().unwrap_or("");
                f.starts_with("schedule_1_row_") || f == "total_tax_due"
            }),
            "expected no amount-limit errors, got {errs:?}"
        );

        // A third decimal is not refused: the official money blur formats it
        // to centavos, half up. The stored draft, the box values and the
        // upload-facing amounts all hold the rounded amount.
        for (typed, expected) in [
            ("2000.005", 2000.01),
            ("2000.5", 2000.5),
            ("2000.50", 2000.5),
        ] {
            let rounded = fill("2551Q", &opened["draft"], json!({"txtATCAmt1": typed}));
            assert_eq!(rounded["rejected"], json!({}), "{typed}: {rounded}");
            assert_eq!(
                rounded["draft"]["schedule_1"][0]["taxable_amount"].as_f64(),
                Some(expected),
                "{typed} stored"
            );
            assert_eq!(
                amount(&rounded["values"], "txtATCAmt1"),
                expected,
                "{typed} shown"
            );
            if typed == "2000.005" {
                let map = agent::field_map(AgentFormKind::Form2551Q, &rounded["draft"]).unwrap();
                assert_eq!(map["txtATCAmt1"], "2,000.01", "{typed} upload");
            }
        }
        let mut amended = opened["draft"].clone();
        set_draft_path(&mut amended, "/is_amended", json!(true));
        for (key, path) in [
            ("frm2551Qv2018:txt15", "creditable_tax_withheld"),
            ("frm2551Qv2018:txt16", "tax_paid_previous"),
            ("frm2551Qv2018:txt17", "other_tax_credit"),
        ] {
            let rounded = fill("2551Q", &amended, json!({key: "2000.005"}));
            assert_eq!(rounded["rejected"], json!({}), "{key}: {rounded}");
            assert_eq!(
                rounded["draft"][path].as_f64(),
                Some(2000.01),
                "{key} stored"
            );
            assert_eq!(amount(&rounded["values"], key), 2000.01, "{key} shown");
            let map = agent::field_map(AgentFormKind::Form2551Q, &rounded["draft"]).unwrap();
            assert_eq!(map[key], "2,000.01", "{key} upload");
        }
        let penalty_keys = [
            ("frm2551Qv2018:txt20", "surcharge"),
            ("frm2551Qv2018:txt21", "interest"),
            ("frm2551Qv2018:txt22", "compromise"),
        ];
        let unlocked = penalty_keys.map(|(key, _)| key);
        let late = open_for(TIN, "2551Q", 2024, 1);
        let sold = fill("2551Q", &late["draft"], json!({"txtATCAmt1": "500000"}));
        for (key, component) in penalty_keys {
            let rounded =
                fill_unlocked("2551Q", &sold["draft"], json!({key: "2000.005"}), &unlocked);
            assert_eq!(rounded["rejected"], json!({}), "{key}: {rounded}");
            assert_eq!(
                rounded["draft"]["penalty_overrides"][component].as_f64(),
                Some(2000.01),
                "{key} stored"
            );
            assert_eq!(amount(&rounded["values"], key), 2000.01, "{key} shown");
            let map = agent::field_map(AgentFormKind::Form2551Q, &rounded["draft"]).unwrap();
            assert_eq!(map[key], "2,000.01", "{key} upload");
        }

        // Over 12-char typed limit with centavos (13 chars): refused AT ENTRY with actionable words
        let over_cents = fill(
            "2551Q",
            &opened["draft"],
            json!({"txtATCAmt1": "1000000000.01"}),
        );
        let msg = over_cents["rejected"]["txtATCAmt1"]
            .as_str()
            .expect("1000000000.01 must be refused at entry");
        assert!(
            msg.contains("12-character") && msg.contains("enter a smaller amount"),
            "{msg}"
        );

        // A negative amount is still refused for its real reason.
        let negative = fill("2551Q", &opened["draft"], json!({"txtATCAmt1": "-100"}));
        assert!(
            negative["rejected"]["txtATCAmt1"]
                .as_str()
                .is_some_and(|m| m.contains("non-negative")),
            "{negative}"
        );

        // Over 12-char typed limit without centavos (13 digits): refused AT ENTRY
        let over_whole = fill(
            "2551Q",
            &opened["draft"],
            json!({"txtATCAmt1": "1000000000000"}),
        );
        assert!(
            over_whole["rejected"]["txtATCAmt1"]
                .as_str()
                .is_some_and(|m| m.contains("12-character")),
            "{over_whole}"
        );

        // Over 12-digit Part II comb limit on Item 15: refused AT ENTRY
        let over_item15 = fill(
            "2551Q",
            &opened["draft"],
            json!({"frm2551Qv2018:txt15": "1000000000000"}),
        );
        let msg15 = over_item15["rejected"]["frm2551Qv2018:txt15"]
            .as_str()
            .expect("Item 15 >= 1e12 must be refused at entry");
        assert!(
            msg15.contains("12-digit") && msg15.contains("enter a smaller amount"),
            "{msg15}"
        );
    }

    #[test]
    fn form_2551q_negative_amounts_agree_across_entry_check_and_queue() {
        setup();
        let opened = open("2551Q", 3);

        // Negative over-limit on Schedule 1 taxable amount: refused AT ENTRY with unified wording
        let neg_over_sched = fill(
            "2551Q",
            &opened["draft"],
            json!({"txtATCAmt1": "-1000000000.01"}),
        );
        let msg_sched = neg_over_sched["rejected"]["txtATCAmt1"]
            .as_str()
            .expect("-1000000000.01 must be refused at entry");
        assert!(
            msg_sched.contains("12-character") && msg_sched.contains("enter a smaller amount"),
            "{msg_sched}"
        );

        // Negative within-limit on Schedule 1 taxable amount: refused AT ENTRY as non-negative
        let neg_small_sched = fill("2551Q", &opened["draft"], json!({"txtATCAmt1": "-0.01"}));
        assert!(
            neg_small_sched["rejected"]["txtATCAmt1"]
                .as_str()
                .is_some_and(|m| m.contains("non-negative")),
            "{neg_small_sched}"
        );

        // Negative over-limit on Item 15 (creditable tax withheld): refused AT ENTRY with unified wording
        let neg_over_15 = fill(
            "2551Q",
            &opened["draft"],
            json!({"frm2551Qv2018:txt15": "-1000000000000"}),
        );
        let msg_15 = neg_over_15["rejected"]["frm2551Qv2018:txt15"]
            .as_str()
            .expect("Item 15 <= -1e12 must be refused at entry");
        assert!(
            msg_15.contains("at most 999,999,999,999.99")
                && msg_15.contains("enter a smaller amount"),
            "{msg_15}"
        );

        // Negative within-limit on Item 15: refused AT ENTRY as non-negative
        let neg_small_15 = fill(
            "2551Q",
            &opened["draft"],
            json!({"frm2551Qv2018:txt15": "-100"}),
        );
        assert!(
            neg_small_15["rejected"]["frm2551Qv2018:txt15"]
                .as_str()
                .is_some_and(|m| m.contains("non-negative")),
            "{neg_small_15}"
        );

        // Check agrees on the same negative over-limit value when present in a draft
        let mut tampered = opened["draft"].clone();
        tampered["creditable_tax_withheld"] = json!(-1_000_000_000_000.0);
        let checked = validated("2551Q", &tampered);
        let errs = checked["errors"].as_array().unwrap();
        assert!(
            errs.iter().any(|e| {
                e["field"] == "creditable_withheld"
                    && e["message"].as_str().is_some_and(|m| {
                        m.contains("at most 999,999,999,999.99")
                            && m.contains("enter a smaller amount")
                    })
            }),
            "Check must emit unified limit wording for -1e12, got {errs:?}"
        );
    }

    #[test]
    fn empty_item15_fill_validates_and_files_zero_as_the_official_form_does() {
        setup();
        let opened = open("2551Q", 3);
        // Clearing Item 15 writes without a refusal, the way the official
        // box accepts an empty value (its onblur only rounds and recomputes).
        let cleared = fill(
            "2551Q",
            &opened["draft"],
            json!({"frm2551Qv2018:txt15": ""}),
        );
        assert_eq!(
            cleared["rejected"],
            json!({}),
            "clearing Item 15 must not be refused at entry: {cleared}"
        );
        // Item 18 computes with zero: the schedule's whole tax due stays payable.
        let draft = cleared["draft"].clone();
        let checked = validated("2551Q", &draft);
        assert!(
            !checked["errors"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["field"] == "creditable_withheld"),
            "an empty Item 15 must validate with no error, got {:?}",
            checked["errors"]
        );
        // The upload writes "0.00" as the official save does.
        let map = agent::field_map(AgentFormKind::Form2551Q, &draft).unwrap();
        assert_eq!(map["frm2551Qv2018:txt15"], "0.00", "txt15 upload: {map:?}");
        // Item 18/19 still compute: with nothing withheld, Item 18 is zero.
        assert_eq!(
            draft["total_tax_credits"].as_f64(),
            Some(0.0),
            "Item 18 computes with zero: {draft}"
        );
        // Items 16 and 17 clear the same way.
        let mut amended = opened["draft"].clone();
        set_draft_path(&mut amended, "/is_amended", json!(true));
        let cleared16 = fill(
            "2551Q",
            &amended,
            json!({"frm2551Qv2018:txt16": "", "frm2551Qv2018:txt17": ""}),
        );
        assert_eq!(
            cleared16["rejected"],
            json!({}),
            "clearing Items 16/17 must not be refused at entry: {cleared16}"
        );
        let checked16 = validated("2551Q", &cleared16["draft"]);
        assert!(
            !checked16["errors"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["field"] == "tax_paid_previous" || e["field"] == "other_tax_credit"),
            "empty Items 16/17 must validate with no error, got {:?}",
            checked16["errors"]
        );
    }

    #[test]
    fn catalog_2551q_row_amount_without_an_atc_is_an_error() {
        setup();
        let opened = open("2551Q", 3);
        let row_error = |validated: &Value| {
            validated["errors"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["field"] == "schedule_1_row_2")
                .cloned()
        };
        let validate = |draft: &Value| {
            call_async(
                "screen_form_validate",
                vec!["2551Q".into(), json(draft.clone())],
            )
            .unwrap()
        };
        // A blank ATC choice on row 2 leaves an unused row: no error.
        let blank = fill("2551Q", &opened["draft"], json!({"drpATC2": ""}));
        assert!(blank["rejected"].get("drpATC2").is_none(), "{blank}");
        assert_eq!(blank["draft"]["schedule_1"][1]["atc"], "");
        assert!(row_error(&validate(&blank["draft"])).is_none());
        // An amount typed on that row has no rate: the filer is told.
        let typed = fill("2551Q", &blank["draft"], json!({"txtATCAmt2": "5000"}));
        assert!(typed["rejected"].get("txtATCAmt2").is_none(), "{typed}");
        assert_eq!(typed["draft"]["schedule_1"][1]["taxable_amount"], 5000.0);
        let validated = validate(&typed["draft"]);
        let error = row_error(&validated).expect("row 2 amount without an ATC");
        assert_eq!(
            error["message"],
            "Schedule 1 row 2 has an amount but no ATC; choose its ATC or clear the amount"
        );
        assert_error_keys_on_screen("2551Q", &validated["errors"]);
    }

    #[test]
    fn catalog_2000_distinguishes_same_code_with_different_tax_calculations() {
        use bir_core::forms::form_2000::Form2000Draft;

        setup();
        let opened = open("2000", 1);
        let choices: Vec<_> = opened["options"]["drpATCCode0"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["label"].as_str().unwrap().starts_with("DS112 —"))
            .collect();
        assert_eq!(choices.len(), 2);
        assert_ne!(choices[0]["value"], choices[1]["value"]);
        for (choice, due) in choices.iter().zip([5.0, 2.0]) {
            // The return as it now stands (saved after the first choice):
            // only that very return saves over its row.
            let current = open("2000", 1);
            let filled = fill(
                "2000",
                &current["draft"],
                json!({
                    "drpATCCode0": choice["value"], "frm2000:sched1:txtTaxBase0": "1000",
                }),
            );
            assert_eq!(filled["rejected"], json!({}));
            assert_eq!(filled["draft"]["schedule1"][0]["atc_code"], "DS112");
            assert_eq!(filled["draft"]["schedule1"][0]["tax_due"], due);
            save("2000", &filled["draft"]);
            let reopened = open("2000", 1);
            let selected: Vec<_> = reopened["options"]["drpATCCode0"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| o["selected"] == true)
                .collect();
            assert_eq!(selected.len(), 1);
            assert_eq!(selected[0]["value"], choice["value"]);
            let map =
                with_database(|db| print_map(db, kind_of("2000")?, &reopened["draft"])).unwrap();
            assert_eq!(map.0.get("drpATCCode0").map(String::as_str), Some("DS112"));
            assert!(!reopened["draft"].to_string().contains("catalog:"));
            let cleared = fill("2000", &reopened["draft"], json!({"drpATCCode0": ""}));
            assert_eq!(cleared["rejected"], json!({}));
            assert_eq!(cleared["draft"]["schedule1"], json!([]));
            let mut queued_form: Form2000Draft =
                serde_json::from_value(reopened["draft"].clone()).unwrap();
            queued_form.lifecycle.status = FilingStatus::Queued;
            let queued = serde_json::to_value(&queued_form).unwrap();
            let refused = fill("2000", &queued, json!({"drpATCCode0": choice["value"]}));
            assert!(refused["rejected"].get("drpATCCode0").is_some());
            assert_eq!(
                serde_json::from_value::<Form2000Draft>(refused["draft"].clone()).unwrap(),
                queued_form
            );
        }
        let invalid = fill(
            "2000",
            &opened["draft"],
            json!({"drpATCCode0": "catalog:999"}),
        );
        assert!(invalid["rejected"].get("drpATCCode0").is_some());
        assert_eq!(invalid["draft"]["schedule1"], opened["draft"]["schedule1"]);
    }

    /// N03: 2550M Schedule 1 ATC rows follow the official popup. A choice in
    /// a new row ticks the ATC, rows sort into popup order, an existing row
    /// keeps its amount when its code changes, an ATC appears once, blank
    /// unticks it, and a queued return refuses the edit.
    #[test]
    fn catalog_2550m_schedule_1_atcs_follow_the_popup() {
        use bir_core::forms::form_2550m::{FORM_2550M_ATCS, Form2550MDraft};

        setup();
        let opened = open("2550M", 7);
        let listed = opened["options"]["frm2550m:txtAtcCde5"].as_array().unwrap();
        assert_eq!(listed.len(), FORM_2550M_ATCS.len());
        assert!(!opened["options"].to_string().contains("See fixtures"));
        assert!(opened["locks"].get("frm2550m:txtAtcCde5").is_none());

        // One batch, the way the page sends a route's edits: the amount is
        // applied after the ATCs that make its row.
        let two = fill(
            "2550M",
            &opened["draft"],
            json!({
                "frm2550m:txtAtcCde1": "VT010",
                "frm2550m:txtAtcCde2": "VB010",
                "frm2550m:txtAmountSales1": "500",
            }),
        );
        assert_eq!(two["rejected"], json!({}));
        let codes = |d: &Value| -> Vec<String> {
            d["sales_schedule"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["atc_code"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(codes(&two["draft"]), ["VB010", "VT010"]);
        assert_eq!(two["draft"]["sales_schedule"][0]["amount"], 500.0);
        assert_eq!(two["draft"]["sales_schedule"][0]["output_tax"], 60.0);
        assert_eq!(two["values"]["frm2550m:txtAtcCde1"], "VB010");
        assert_eq!(two["values"]["frm2550m:txtAtcCde2"], "VT010");

        let amount = fill(
            "2550M",
            &two["draft"],
            json!({"frm2550m:txtAmountSales2": "1000"}),
        );
        assert_eq!(amount["rejected"], json!({}));
        let changed = fill(
            "2550M",
            &amount["draft"],
            json!({"frm2550m:txtAtcCde2": "VS010"}),
        );
        assert_eq!(changed["rejected"], json!({}));
        assert_eq!(codes(&changed["draft"]), ["VB010", "VS010"]);
        assert_eq!(changed["draft"]["sales_schedule"][1]["amount"], 1000.0);

        let duplicate = fill(
            "2550M",
            &changed["draft"],
            json!({"frm2550m:txtAtcCde1": "VS010"}),
        );
        assert!(duplicate["rejected"].get("frm2550m:txtAtcCde1").is_some());
        let cleared = fill(
            "2550M",
            &changed["draft"],
            json!({"frm2550m:txtAtcCde1": ""}),
        );
        assert_eq!(codes(&cleared["draft"]), ["VS010"]);

        let mut queued_form: Form2550MDraft =
            serde_json::from_value(changed["draft"].clone()).unwrap();
        queued_form.lifecycle.status = FilingStatus::Queued;
        let queued = serde_json::to_value(&queued_form).unwrap();
        let refused = fill("2550M", &queued, json!({"frm2550m:txtAtcCde3": "VC010"}));
        assert!(refused["rejected"].get("frm2550m:txtAtcCde3").is_some());
        assert_eq!(codes(&refused["draft"]), ["VB010", "VS010"]);
    }

    /// N04: 1601C Schedule I shows the three printed rows plus this version's
    /// runtime rows through 12; row 13 remains only to carry the cap refusal.
    #[test]
    fn rows_1601c_schedule_i_table_saves() {
        setup();
        let form = schema_entry("1601C").unwrap();
        let items: Vec<&Value> = form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["items"].as_array().unwrap())
            .collect();
        let table = items
            .iter()
            .find(|it| it["keys"][0][0] == "frm1601c:sched1:txtMonthYear0")
            .expect("Schedule I table");
        assert_eq!(table["rows"], 13);
        assert_eq!(table["cols"][0]["l"], "1 Previous Month/s (MM/YYYY)");
        assert_eq!(table["cols"][4]["t"], "money");
        assert!(table["cols"][6].get("c").is_some());
        // Each row box sits in the table only; templates and selectors hide.
        for it in &items {
            for f in it["f"].as_array().into_iter().flatten() {
                let k = f["k"].as_str().unwrap();
                if k.contains("{N>=") || k.starts_with("chkScheduleDelete") {
                    assert_eq!(f["t"], "hidden", "{k}");
                }
                assert!(
                    k.contains("{N>=") || !k.starts_with("frm1601c:sched1:txtMonthYear"),
                    "{k}"
                );
            }
        }

        let opened = open("1601C", 7);
        assert!(
            opened["locks"]
                .get("frm1601c:sched1:txtMonthYear1")
                .is_none()
        );
        let filled = fill(
            "1601C",
            &opened["draft"],
            json!({
                "frm1601c:sched1:txtMonthYear0": "05/2026",
                "frm1601c:sched1:txtDatePaid0": "06/10/2026",
                "frm1601c:sched1:txtTaxPaid0": "1000",
                "frm1601c:sched1:txtShouldTaxDue0": "1500",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        assert_eq!(
            filled["draft"]["schedule_1"][0]["previous_month"],
            "05/2026"
        );
        assert_eq!(
            amount(&filled["values"], "frm1601c:sched1:txtAdjustments0"),
            500.0
        );
        let long = fill(
            "1601C",
            &filled["draft"],
            json!({"frm1601c:sched1:txtMonthYear0": "May 2026"}),
        );
        assert!(
            long["rejected"]
                .get("frm1601c:sched1:txtMonthYear0")
                .is_some()
        );
        let blank = fill(
            "1601C",
            &filled["draft"],
            json!({"frm1601c:sched1:txtMonthYear2": ""}),
        );
        assert_eq!(blank["draft"]["schedule_1"].as_array().unwrap().len(), 1);

        let fourth = fill(
            "1601C",
            &blank["draft"],
            json!({
                "frm1601c:sched1:txtMonthYear3": "07/2026",
                "frm1601c:sched1:txtDatePaid3": "08/10/2026",
                "frm1601c:sched1:txtTaxPaid3": "2000",
                "frm1601c:sched1:txtShouldTaxDue3": "2500",
            }),
        );
        assert_eq!(fourth["rejected"], json!({}));
        assert_eq!(
            fourth["draft"]["schedule_1"][3]["previous_month"],
            "07/2026"
        );

        let capped = fill(
            "1601C",
            &fourth["draft"],
            json!({"frm1601c:sched1:txtMonthYear12": "09/2026"}),
        );
        assert_eq!(
            capped["rejected"]["frm1601c:sched1:txtMonthYear12"],
            "This schedule takes up to 12 rows in this version."
        );
        let huge = fill(
            "1601C",
            &fourth["draft"],
            json!({"frm1601c:sched1:txtMonthYear999999999": "09/2026"}),
        );
        assert_eq!(
            huge["rejected"]["frm1601c:sched1:txtMonthYear999999999"],
            "This schedule takes up to 12 rows in this version."
        );

        save("1601C", &fourth["draft"]);
        let reopened = open("1601C", 7);
        assert_eq!(
            reopened["values"]["frm1601c:sched1:txtMonthYear0"],
            "05/2026"
        );
        assert_eq!(
            reopened["values"]["frm1601c:sched1:txtMonthYear3"],
            "07/2026"
        );
    }

    #[test]
    fn month_year_1601c_cap_is_enforced_before_resize() {
        setup();
        let mut draft = open("1601C", 7)["draft"].clone();
        let error = super::catalogs::fill_1601c_month_year(&mut draft, 1000, &json!("09/2026"))
            .expect_err("the direct fill refuses out-of-cap rows before resizing");
        assert_eq!(error, "This schedule takes up to 12 rows in this version.");
        assert!(draft["schedule_1"].as_array().unwrap().len() < 1001);
    }

    /// The assistant writes the same runtime rows the page exposes, and the
    /// computed field map carries them to the upload writers.
    #[test]
    fn dynamic_schedule_rows_are_assistant_writable() {
        use bir_core::forms::agent::{self, AgentFormKind};
        setup();

        let kind = AgentFormKind::from_code("1601C").unwrap();
        let mut draft = open("1601C", 7)["draft"].clone();
        for (row, month) in [(3, "04/2026"), (4, "03/2026")] {
            agent::fill(
                kind,
                &mut draft,
                &format!("frm1601c:sched1:txtMonthYear{row}"),
                &json!(month),
                None,
            )
            .unwrap();
            agent::fill(
                kind,
                &mut draft,
                &format!("frm1601c:sched1:txtTaxPaid{row}"),
                &json!("100.00"),
                None,
            )
            .unwrap();
        }
        agent::compute(kind, &mut draft).unwrap();
        let map = agent::field_map(kind, &draft).unwrap();
        assert_eq!(map["frm1601c:sched1:txtMonthYear3"], "04/2026");
        assert_eq!(map["frm1601c:sched1:txtMonthYear4"], "03/2026");

        let kind = AgentFormKind::from_code("2200A").unwrap();
        let mut draft = open("2200A", 1)["draft"].clone();
        for row in 1..=5 {
            for (column, value) in [
                ("Atc", "997"),
                ("Desc", "ASSISTANT PRODUCT"),
                ("Bracket", "PER LITER"),
                ("Rate", "10"),
                ("Taxable", "440.00"),
                ("Due", "44.00"),
            ] {
                agent::fill(
                    kind,
                    &mut draft,
                    &format!("frm2200Av2020:txtSched1_xa_others{row}_{column}"),
                    &json!(value),
                    None,
                )
                .unwrap();
            }
        }
        agent::compute(kind, &mut draft).unwrap();
        let map = agent::field_map(kind, &draft).unwrap();
        assert_eq!(
            map["frm2200Av2020:txtSched1_xa_others4_Desc"],
            "ASSISTANT PRODUCT"
        );
        assert_eq!(map["frm2200Av2020:txtSched1_xa_others5_Due"], "44.00");

        let mut sparse = open("2200A", 1)["draft"].clone();
        let error = agent::fill(
            kind,
            &mut sparse,
            "frm2200Av2020:txtSched1_xa_others4_Atc",
            &json!("997"),
            None,
        )
        .expect_err("a new Others row needs the earlier rows complete");
        assert_eq!(error, "ATC is required in row #1");

        let mut partial = sparse.clone();
        for (column, value, sentence) in [
            ("Atc", "997", "Description is required in row #1"),
            (
                "Desc",
                "X",
                "Tax Bracket/Unit of Measure is required in row #1",
            ),
            (
                "Bracket",
                "PER LITER",
                "Applicable Tax Rate is required in row #1",
            ),
        ] {
            agent::fill(
                kind,
                &mut partial,
                &format!("frm2200Av2020:txtSched1_xa_others1_{column}"),
                &json!(value),
                None,
            )
            .unwrap();
            let error = agent::fill(
                kind,
                &mut partial,
                "frm2200Av2020:txtSched1_xa_others4_Atc",
                &json!("997"),
                None,
            )
            .expect_err("row four still needs row one complete");
            assert_eq!(error, sentence);
        }

        let mut invalid = open("2200A", 1)["draft"].clone();
        invalid["others"] = json!([{"atc_digits":"99"}]);
        assert_eq!(
            agent::dynamic_schedule_write_refusal(
                kind,
                &invalid,
                "frm2200Av2020:txtSched1_xa_others4_Atc",
                &json!("997"),
            ),
            Some("Please supply valid ATC Code for row #1".to_string())
        );

        let mut row_two_positive = open("2200A", 1)["draft"].clone();
        agent::fill(
            kind,
            &mut row_two_positive,
            "frm2200Av2020:txtSched1_xa_others2_Desc",
            &json!("ROW TWO"),
            None,
        )
        .expect("a printed row stays writable while row one is incomplete");

        let mut existing_row_four = row_two_positive.clone();
        existing_row_four["others"] = json!([{}, {}, {}, {"description":"LEGACY ROW"}]);
        agent::fill(
            kind,
            &mut existing_row_four,
            "frm2200Av2020:txtSched1_xa_others4_Bracket",
            &json!("PER LITER"),
            None,
        )
        .expect("an already-started runtime row stays editable");

        let error = agent::fill(
            kind,
            &mut sparse,
            "frm2200Av2020:txtSched1_xa_others13_Atc",
            &json!("997"),
            None,
        )
        .expect_err("row thirteen is past this version's cap");
        assert_eq!(error, "This schedule takes up to 12 rows in this version.");
    }

    /// N04: 2200P rows added past the 27 official ones save. The page
    /// appends them (addRowSched1) and the upload carries them; the probe
    /// now binds rows 28-41, which an "Added rows" table shows.
    #[test]
    fn rows_2200p_added_rows_save() {
        setup();
        let form = schema_entry("2200P").unwrap();
        // In whichever part the layout puts it (PR 11: Part V Schedule 1).
        let table = form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|part| part["items"].as_array().unwrap())
            .find(|it| it["keys"][0][0] == "frm2200P:txtSched1ATC28")
            .expect("added rows table")
            .clone();
        assert_eq!(
            (table["rows"].clone(), table["start"].clone()),
            (json!(14), json!(28))
        );

        let opened = open("2200P", 7);
        let filled = fill(
            "2200P",
            &opened["draft"],
            json!({
                "frm2200P:txtSched1ATC28": "999",
                "frm2200P:txtSched1Description28": "Added product",
                "frm2200P:txtSched1ApplicableRate28": "10",
                "frm2200P:txtSched1BasicExciseTaxDue28": "500",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        assert_eq!(filled["draft"]["schedule"].as_array().unwrap().len(), 28);
        save("2200P", &filled["draft"]);
        let reopened = open("2200P", 7);
        assert_eq!(reopened["values"]["frm2200P:txtSched1ATC28"], "999");
        let map = with_database(|db| print_map(db, kind_of("2200P")?, &reopened["draft"])).unwrap();
        assert_eq!(
            map.0
                .get("frm2200P:sched1AddedRowCount")
                .map(String::as_str),
            Some("1")
        );
    }

    /// N04: 1702RT "(Add more...)" rows save. One row shows from the draft
    /// (the upload carries the modal rows only once two are saved); two
    /// rows fold the item into OTHERS with their subtotal.
    #[test]
    fn rows_1702rt_add_more_rows_save() {
        setup();
        let form = schema_entry("1702RT").unwrap();
        let tables: Vec<&Value> = form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["items"].as_array().unwrap())
            .filter(|it| {
                it["keys"][0][0]
                    .as_str()
                    .is_some_and(|k| k.ends_with(".1C1"))
            })
            .collect();
        assert_eq!(tables.len(), 6);
        assert!(tables.iter().all(|t| t["rows"] == 12));

        let opened = open("1702RT", 0);
        let one = fill(
            "1702RT",
            &opened["draft"],
            json!({
                "frm1702RT:txtPg2Pt4I54.1C1": "Credit A",
                "frm1702RT:txtPg2Pt4I54.1C2": "100",
            }),
        );
        assert_eq!(one["rejected"], json!({}));
        assert_eq!(one["values"]["frm1702RT:txtPg2Pt4I54.1C1"], "Credit A");
        let two = fill(
            "1702RT",
            &one["draft"],
            json!({
                "frm1702RT:txtPg2Pt4I54.2C1": "Credit B",
                "frm1702RT:txtPg2Pt4I54.2C2": "50",
            }),
        );
        assert_eq!(two["rejected"], json!({}));
        assert_eq!(two["values"]["frm1702RT:txtPg2Pt4I54C1"], "OTHERS");
        assert_eq!(amount(&two["values"], "frm1702RT:txtPg2Pt4I54C2"), 150.0);

        save("1702RT", &two["draft"]);
        let reopened = open("1702RT", 0);
        assert_eq!(
            reopened["draft"]["more_rows"]["item_54"],
            two["draft"]["more_rows"]["item_54"]
        );
        assert_eq!(
            amount(&reopened["values"], "frm1702RT:txtPg2Pt4I54.2C2"),
            50.0
        );
    }

    /// N04: 1800 and 2000OT schedules are tables of every row the draft
    /// keeps; a row past the five the page opens with saves.
    #[test]
    fn rows_1800_and_2000ot_schedule_tables_save() {
        setup();
        for (code, first, extra, count) in [
            (
                "1800",
                "frm1800v2018:schedA:txtParticulars0",
                "frm1800v2018:schedA:txtParticulars6",
                15,
            ),
            (
                "1800",
                "frm1800v2018:schedB1:txtOCT0",
                "frm1800v2018:schedB1:txtOCT6",
                15,
            ),
            (
                "2000OT",
                "frm2000OT:sched1A:txtOCTNo0",
                "frm2000OT:sched1A:txtOCTNo6",
                15,
            ),
            (
                "2000OT",
                "frm2000OT:sched1B:txtNameOfCorpStock0",
                "frm2000OT:sched1B:txtNameOfCorpStock6",
                13,
            ),
        ] {
            let form = schema_entry(code).unwrap();
            let items: Vec<&Value> = form["parts"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|p| p["items"].as_array().unwrap())
                .collect();
            let table = items
                .iter()
                .find(|it| it["keys"][0][0] == first)
                .unwrap_or_else(|| panic!("{code} table at {first}"));
            assert_eq!(table["rows"], count, "{code} {first}");
            // A row box sits in the table only.
            assert!(
                items
                    .iter()
                    .flat_map(|it| it["f"].as_array().into_iter().flatten())
                    .all(|f| f["k"] != first),
                "{code} {first} is still a loose box"
            );
            let opened = open(code, 1);
            let filled = fill(code, &opened["draft"], json!({ extra: "Row seven" }));
            assert_eq!(filled["rejected"], json!({}), "{code} {extra}");
            save(code, &filled["draft"]);
            let reopened = open(code, 1);
            assert_eq!(
                reopened["values"][extra].as_str().map(str::to_uppercase),
                Some("ROW SEVEN".to_string()),
                "{code} {extra}"
            );
        }
    }

    /// N04: "(more...)"/"More"/"Add row" rows of 1702EX, 1707 and 2200M are
    /// tables, and a continuation row saves through the probed bindings.
    #[test]
    fn rows_popup_tables_save() {
        setup();
        for (code, period, first, rows, edits, check) in [
            (
                "1702EX",
                0,
                "frm1702EX:txtPg3Pt6S1I17_1Col1",
                12,
                json!({
                    "frm1702EX:txtPg3Pt6S1I17_1Col1": "Other A",
                    "frm1702EX:txtPg3Pt6S1I17_1Col2": "100",
                    "frm1702EX:txtPg3Pt6S1I17_2Col1": "Other B",
                    "frm1702EX:txtPg3Pt6S1I17_2Col2": "50",
                }),
                ("frm1702EX:txtPg3Pt6S1I17_2Col1", "OTHER B"),
            ),
            (
                "1707",
                1,
                "frm1707:txtPg2Pt4S2_1Col1",
                12,
                json!({
                    "frm1707:txtPg2Pt4S2_1Col1": "Corp D",
                    "frm1707:txtPg2Pt4S2_2Col1": "Corp E",
                }),
                ("frm1707:txtPg2Pt4S2_2Col1", "CORP E"),
            ),
            (
                "2200M",
                7,
                "frm2200M:txtSched1ATC11",
                12,
                json!({
                    "frm2200M:txtSched1_description11": "Added mineral",
                    "frm2200M:txtSched1_LocallyExtractedTaxDueF11": "250",
                }),
                ("frm2200M:txtSched1_description11", "ADDED MINERAL"),
            ),
        ] {
            let form = schema_entry(code).unwrap();
            let table = form["parts"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|p| p["items"].as_array().unwrap())
                .find(|it| it["keys"][0][0] == first)
                .unwrap_or_else(|| panic!("{code} table at {first}"))
                .clone();
            assert_eq!(table["rows"], rows, "{code}");
            let opened = open(code, period);
            let filled = fill(code, &opened["draft"], edits);
            assert_eq!(filled["rejected"], json!({}), "{code}");
            save(code, &filled["draft"]);
            let reopened = open(code, period);
            assert_eq!(
                reopened["values"][check.0].as_str().map(str::to_uppercase),
                Some(check.1.to_string()),
                "{code} {}",
                check.0
            );
        }
    }

    /// N04: 2200S "Others (specify)" rows are one table; an added row saves,
    /// its rate through the host (the probe could not bind it) and its tax
    /// due computed as rate x volume.
    #[test]
    fn rows_2200s_others_rows_save() {
        setup();
        let form = schema_entry("2200S").unwrap();
        let table = form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["items"].as_array().unwrap())
            .find(|it| it["keys"][0][0] == "frm2200S:txtsched1Atc0")
            .expect("Others table")
            .clone();
        assert_eq!(table["rows"], 12);
        assert!(table["cols"][6].get("c").is_some() && table["cols"][3].get("c").is_none());

        let opened = open("2200S", 7);
        assert!(
            opened["locks"]
                .get("frm2200S:txtsched1AppTaxRate1")
                .is_none()
        );
        let filled = fill(
            "2200S",
            &opened["draft"],
            json!({
                // Schedule 1 belongs to a payment on actual removal.
                "frm2200S:chkPymntManner_1": "true",
                "frm2200S:txtsched1Atc1": "XB999",
                "frm2200S:txtsched1Desc1": "Other drink",
                "frm2200S:txtsched1AppTaxRate1": "6.5",
                "frm2200S:txtsched1VolumeRemovals1": "100",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        assert_eq!(filled["draft"]["others"][1]["rate"], 6.5);
        assert_eq!(
            amount(&filled["values"], "frm2200S:txtsched1BasicTaxDue1"),
            650.0
        );
        let bad = fill(
            "2200S",
            &filled["draft"],
            json!({"frm2200S:txtsched1AppTaxRate1": "1000"}),
        );
        assert!(
            bad["rejected"]
                .get("frm2200S:txtsched1AppTaxRate1")
                .is_some()
        );
        save("2200S", &filled["draft"]);
        let reopened = open("2200S", 7);
        assert_eq!(reopened["values"]["frm2200S:txtsched1Atc1"], "XB999");
    }

    /// N04: 2552 Part V popup rows (row 5 on) save for the schedule Item 11
    /// selects; the other schedules' boxes refuse edits, since all three
    /// keep their rows in one draft list.
    #[test]
    fn rows_2552_popup_rows_follow_item_11() {
        use bir_core::forms::form_2552::{Form2552Draft, Form2552Transaction};

        setup();
        let form = schema_entry("2552").unwrap();
        for s in 1..=3 {
            let first = format!("frm2552:txtPg2Pt5Sch{s}_1Col1");
            // Part V is its own part since PR 9's printed layout.
            let part = form["parts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|part| part["n"] == "Part V · Details of Taxable Transactions")
                .expect("2552 Part V");
            let table = part["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|it| it["keys"][0][0] == first.as_str())
                .unwrap_or_else(|| panic!("2552 Schedule {s} table"))
                .clone();
            assert_eq!(
                (table["rows"].clone(), table["start"].clone()),
                (json!(9), json!(5))
            );
        }

        let opened = open("2552", 3);
        let mut typed: Form2552Draft = serde_json::from_value(opened["draft"].clone()).unwrap();
        typed.set_transaction(Form2552Transaction::SecondaryOffering);
        let draft = serde_json::to_value(&typed).unwrap();
        let other = fill(
            "2552",
            &draft,
            json!({"frm2552:txtPg2Pt5Sch2_1Col2": "Seller X"}),
        );
        assert!(
            other["rejected"]
                .get("frm2552:txtPg2Pt5Sch2_1Col2")
                .is_some()
        );
        let filled = fill(
            "2552",
            &draft,
            json!({
                "frm2552:txtPg2Pt5Sch3_1Col1": "03/10/2026",
                "frm2552:txtPg2Pt5Sch3_1Col2": "Seller Five",
                "frm2552:txtPg2Pt5Sch3_1Col6": "1000",
                "frm2552:txtPg2Pt5Sch3_1Col7": "4",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        assert_eq!(filled["draft"]["schedule"][4]["seller"], "Seller Five");
        // The other schedules' popup boxes show nothing of Schedule 3's rows.
        assert_eq!(filled["values"].get("frm2552:txtPg2Pt5Sch2_1Col2"), None);
        save("2552", &filled["draft"]);
        let reopened = open("2552", 3);
        assert_eq!(
            reopened["values"]["frm2552:txtPg2Pt5Sch3_1Col2"]
                .as_str()
                .map(str::to_uppercase),
            Some("SELLER FIVE".to_string())
        );
    }

    /// N04: 1600WP Part II rows follow the ATC popup: choosing an ATC ticks
    /// it (at most two, the category's), its tax base saves, and rate and
    /// tax withheld follow.
    #[test]
    fn rows_1600wp_part_ii_follows_the_popup() {
        setup();
        let form = schema_entry("1600WP").unwrap();
        let table = form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["items"].as_array().unwrap())
            .find(|it| it["keys"][0][0] == "frm1600WP:txtAtcCode1")
            .expect("Part II table")
            .clone();
        assert_eq!(table["rows"], 2);
        assert_eq!(table["cols"][0]["t"], "sel");
        assert!(table["cols"][0].get("c").is_none() && table["cols"][3].get("c").is_some());

        let opened = open("1600WP", 7);
        assert!(opened["locks"].get("frm1600WP:txtAtcCode1").is_none());
        let filled = fill(
            "1600WP",
            &opened["draft"],
            json!({
                "frm1600WP:AnyTaxHeld_1": "true",
                "frm1600WP:CategoryAgent": "G",
                "frm1600WP:txtAtcCode1": "WB191",
                "frm1600WP:txtTaxBase1": "10000",
            }),
        );
        let listed = filled["options"]["frm1600WP:txtAtcCode1"]
            .as_array()
            .unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(filled["rejected"], json!({}));
        assert_eq!(filled["draft"]["atc_rows"][0]["atc_code"], "WB191");
        assert_eq!(
            amount(&filled["values"], "frm1600WP:txtTaxbeWithHeld1"),
            400.0
        );
        save("1600WP", &filled["draft"]);
        let reopened = open("1600WP", 7);
        assert_eq!(reopened["values"]["frm1600WP:txtAtcCode1"], "WB191");
        let cleared = fill(
            "1600WP",
            &reopened["draft"],
            json!({"frm1600WP:txtAtcCode1": ""}),
        );
        assert_eq!(cleared["draft"]["atc_rows"], json!([]));
    }

    /// N04: 1701A Items 42 and 51 "(add more...)" rows save; two rows fold
    /// Item 42 into OTHERS, and the spouse cells save through the host.
    #[test]
    fn rows_1701a_add_more_rows_save() {
        setup();
        let form = schema_entry("1701A").unwrap();
        let tables: Vec<&Value> = form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["items"].as_array().unwrap())
            .filter(|it| {
                it["keys"][0][0]
                    .as_str()
                    .is_some_and(|k| k.starts_with("frm1701A:txtmodalPartIV"))
            })
            .collect();
        assert_eq!(tables.len(), 2);

        let opened = open("1701A", 0);
        assert!(
            opened["locks"]
                .get("frm1701A:txtmodalPartIVA_5C3")
                .is_none()
        );
        let filled = fill(
            "1701A",
            &opened["draft"],
            json!({
                // Part IV.A opens with a graduated-rate ATC.
                "frm1701A:optTaxType_1": "true",
                "frm1701A:optATC_1": "true",
                "frm1701A:txtmodalPartIVADesc_1C1": "Rental income",
                "frm1701A:txtmodalPartIVA_1C2": "500",
                "frm1701A:txtmodalPartIVADesc_2C1": "Royalty income",
                "frm1701A:txtmodalPartIVA_2C2": "1000",
                "frm1701A:txtmodalPartIVA_5C3": "250",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        let rows = filled["draft"]["other_income_more"].as_array().unwrap();
        // The spouse cell starts row 5; a return without a joint spouse
        // keeps the spouse column at zero, as the page does.
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[4]["spouse"], 0.0);
        assert_eq!(filled["draft"]["other_income_42_description"], "OTHERS");
        assert_eq!(rows[1]["description"], "Royalty income");
        save("1701A", &filled["draft"]);
        let reopened = open("1701A", 0);
        assert_eq!(
            reopened["draft"]["other_income_more"][1]["taxpayer"],
            filled["draft"]["other_income_more"][1]["taxpayer"]
        );
    }

    /// N04: 2550Q Schedules 1, 3 and 4 are tables of every row, kept
    /// gap-free (the upload leaves empty rows out), with dates through the
    /// host; the Items 19, 42, 47 and 56 popup rows are tables of their own.
    #[test]
    fn rows_2550q_schedules_and_popups_save() {
        setup();
        let form = schema_entry("2550Q").unwrap();
        let items: Vec<&Value> = form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["items"].as_array().unwrap())
            .collect();
        let table = |first: &str| {
            items
                .iter()
                .find(|it| it["keys"][0][0] == first)
                .unwrap_or_else(|| panic!("2550Q table at {first}"))
        };
        assert_eq!(table("txtDatePurchase10")["rows"], 12);
        assert_eq!(table("txtDateCovered30")["rows"], 12);
        assert_eq!(table("txtDate40")["rows"], 12);
        for item in ["19", "42", "47", "56"] {
            let first = format!("frm2550qv2024:totalTaxPayableNo{item}Description0");
            assert_eq!(table(&first)["rows"], 12);
        }
        // Items 42, 47 and 56 are each their own printed item now (R3): the
        // popup row templates the extracted Item 42 table hid stay hidden,
        // each in its own item.
        for item in ["42", "47", "56"] {
            let printed = items
                .iter()
                .find(|it| it["no"] == item)
                .unwrap_or_else(|| panic!("2550Q item {item}"));
            for column in ["Description", "Amount"] {
                let key = format!("frm2550qv2024:totalTaxPayableNo{item}{column}{{N>=0}}");
                let field = printed["f"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|f| f["k"] == key.as_str())
                    .unwrap_or_else(|| panic!("{key} in item {item}"));
                assert_eq!(field["t"], "hidden", "{key}");
            }
        }
        // A row box sits in its table only, though the extractor split the
        // first two rows across two parts.
        let loose: Vec<&str> = items
            .iter()
            .flat_map(|it| it["f"].as_array().into_iter().flatten())
            .filter_map(|f| f["k"].as_str())
            .collect();
        for key in [
            "txtNameWithHoldingAgent30",
            "txtDateCovered31",
            "txtAmountPurchase10",
        ] {
            assert!(!loose.contains(&key), "{key} is still a loose box");
        }

        let opened = open("2550Q", 2);
        assert!(opened["locks"].get("txtNameWithHoldingAgent30").is_none());
        let gap = fill(
            "2550Q",
            &opened["draft"],
            json!({"txtNameWithHoldingAgent32": "Too far"}),
        );
        assert!(gap["rejected"].get("txtNameWithHoldingAgent32").is_some());
        let filled = fill(
            "2550Q",
            &opened["draft"],
            json!({
                "txtDateCovered30": "04/01/2026",
                "txtDateCovered3To0": "06/30/2026",
                "txtNameWithHoldingAgent30": "Agent One",
                "txtIncomePayment30": "10000",
                "txtTotalTaxWithHeld30": "500",
                "txtNameWithHoldingAgent31": "Agent Two",
                "txtIncomePayment31": "2000",
                "txtNameWithHoldingAgent32": "Agent Three",
                "frm2550qv2024:totalTaxPayableNo42Description0": "Other A",
                "frm2550qv2024:totalTaxPayableNo42Amount0": "100",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        let rows = filled["draft"]["schedule_3"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[0]["period_from"],
            json!({"year": 2026, "month": 4, "day": 1})
        );
        assert_eq!(filled["values"]["txtNameWithHoldingAgent32"], "Agent Three");
        assert_eq!(
            filled["draft"]["item_42_additional_rows"][0]["description"],
            "Other A"
        );
        let bad = fill(
            "2550Q",
            &filled["draft"],
            json!({"txtDate40": "13/40/2026"}),
        );
        assert!(bad["rejected"].get("txtDate40").is_some());

        // Clearing row 2 removes it; row 3 moves up, as the upload sends it.
        let cleared = fill(
            "2550Q",
            &filled["draft"],
            json!({"txtNameWithHoldingAgent31": "", "txtIncomePayment31": ""}),
        );
        assert_eq!(cleared["rejected"], json!({}));
        assert_eq!(
            cleared["values"]["txtNameWithHoldingAgent31"],
            "Agent Three"
        );

        save("2550Q", &filled["draft"]);
        let reopened = open("2550Q", 2);
        assert_eq!(reopened["values"]["txtDateCovered30"], "4/01/2026");
        assert_eq!(
            reopened["values"]["txtNameWithHoldingAgent32"],
            "Agent Three"
        );
    }

    /// Item 4: 2200AN's per-row Basic Excise Tax Due is the filer's entry on
    /// the official page (rules/forms/2200an-v2018: computed false, no
    /// calculation); what the page computes are the Schedule 1A and 1B
    /// totals and Item 16, which follow the rows here.
    #[test]
    fn excise_2200an_totals_follow_the_typed_row_tax_due() {
        setup();
        let opened = open("2200AN", 7);
        assert!(
            opened["locks"]
                .get("frm2200ANv2018:txtXG021TaxDue")
                .is_none()
        );
        let filled = fill(
            "2200AN",
            &opened["draft"],
            json!({
                "frm2200ANv2018:txtXG021TaxDue": "1000",
                "frm2200ANv2018:txtXG022TaxDue": "250.50",
                "frm2200ANv2018:txtXG100TaxDue": "500",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        let v = &filled["values"];
        assert_eq!(amount(v, "frm2200ANv2018:txtBasicExciseTaxDue"), 1_250.5);
        assert_eq!(
            amount(v, "frm2200ANv2018:txtBasicExciseTaxDueNonEssentialGoods"),
            500.0
        );
        assert_eq!(amount(v, "frm2200ANv2018:txt16"), 1_750.5);
    }

    /// Item 3: 1601EQ ATCs are chosen from the popup list on every row (the
    /// probe could not bind them: rows re-sort into popup order); rows 7-30
    /// are one table instead of loose boxes, and rows past 30 hide.
    /// 1700 shows the January 2018 page the model uploads; Schedule 1's
    /// employer boxes and the spouse's TIN are written by the host
    /// (rows_1700), including the "(add more...)" rows once Item 4 folds.
    #[test]
    fn dummy_tin_requires_the_explicit_development_override() {
        const PROBE: &str = "BIR_TIN_OVERRIDE_PROBE";
        if let Ok(mode) = std::env::var(PROBE) {
            setup();
            let opened = open("1700", 0);
            let mut draft = opened["draft"].clone();
            draft["tin"] = json!("00000000000000");
            let checked =
                call_async("screen_form_validate", vec!["1700".into(), json(draft)]).unwrap();
            let invalid_tin = checked["errors"].as_array().unwrap().iter().any(|e| {
                e["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("incorrect TIN"))
            });
            assert_eq!(invalid_tin, mode == "strict" || !cfg!(debug_assertions));
            return;
        }
        // Environment changes are isolated in child processes, so parallel
        // form tests keep their normal validation behavior.
        for mode in ["strict", "demo"] {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "screen_form_module::tests::dummy_tin_requires_the_explicit_development_override", "--nocapture"])
                .env(PROBE, mode)
                .env("EBIR_RELAXED_VALIDATION", if mode == "demo" { "1" } else { "0" })
                .status().unwrap();
            assert!(status.success(), "{mode} TIN validation probe failed");
        }
    }

    #[test]
    fn form_1700_shows_the_2018_page_and_writes_its_employers() {
        setup();
        let keys = schema_keys("1700");
        assert!(keys.contains("frm1700:txtPg1I1Year"));
        assert!(keys.contains("frm1700:txtPg2I4_12PartVIEmployerName1"));
        assert!(!keys.contains("frm1700:txtYear"), "2013 controls are gone");

        let opened = open("1700", 0);
        let tin = |row: &str| {
            json!({
                format!("frm1700:txtPg2I{row}PartVIEmployerTIN1"): "123",
                format!("frm1700:txtPg2I{row}PartVIEmployerTIN2"): "456",
                format!("frm1700:txtPg2I{row}PartVIEmployerTIN3"): "789",
                format!("frm1700:txtPg2I{row}PartVIEmployerBranchCode"): "00000",
            })
        };
        let mut edits = json!({
            "frm1700:rdoPg1I6TaxpayerTypeE": "true",
            "frm1700:txtPg2I1PartVIEmployerName1": "First Employer",
            "frm1700:txtPg2ISched1c_1REG": "500000",
            "frm1700:txtPg2ISched1e_1TW": "20000",
        });
        edits
            .as_object_mut()
            .unwrap()
            .extend(tin("1").as_object().unwrap().clone());
        let filled = fill("1700", &opened["draft"], edits);
        assert_eq!(filled["rejected"], json!({}));
        assert_eq!(filled["draft"]["employers"][0]["tin"], "12345678900000");
        let values = &filled["values"];
        assert_eq!(
            values["frm1700:txtPg2I1PartVIEmployerName1"],
            "FIRST EMPLOYER"
        );
        assert_eq!(values["frm1700:txtPg2I1PartVIEmployerTIN2"], "456");
        assert_eq!(amount(values, "frm1700:txtPg2I42A"), 500_000.0);

        // The spouse's TIN waits for a joint return.
        let refused = fill(
            "1700",
            &filled["draft"],
            json!({"frm1700:txtPg1I18STIN1": "111"}),
        );
        assert!(refused["rejected"].get("frm1700:txtPg1I18STIN1").is_some());

        // A popup row past the next one is refused; filling 4_2 folds Item 4.
        let early = fill(
            "1700",
            &filled["draft"],
            json!({"frm1700:txtPg2I4_2PartVIEmployerName1": "Too Early"}),
        );
        assert!(
            early["rejected"]
                .get("frm1700:txtPg2I4_2PartVIEmployerName1")
                .is_some()
        );
        let four = fill(
            "1700",
            &filled["draft"],
            json!({
                "frm1700:txtPg2I2PartVIEmployerName1": "Second",
                "frm1700:txtPg2I3PartVIEmployerName1": "Third",
                "frm1700:txtPg2I4PartVIEmployerName1": "Fourth",
                "frm1700:txtPg2ISched1c_4REG": "1000",
            }),
        );
        assert_eq!(four["rejected"], json!({}));
        let folded = fill(
            "1700",
            &four["draft"],
            json!({
                "frm1700:txtPg2I4_2PartVIEmployerName1": "Fifth",
                "frm1700:txtPg2ISched1c_4_2REG": "2000",
            }),
        );
        assert_eq!(folded["rejected"], json!({}));
        let values = &folded["values"];
        assert_eq!(values["frm1700:txtPg2I4PartVIEmployerName1"], "OTHERS");
        assert_eq!(values["frm1700:txtPg2I4_1PartVIEmployerName1"], "FOURTH");
        assert_eq!(values["frm1700:txtPg2I4_2PartVIEmployerName1"], "FIFTH");
        assert_eq!(amount(values, "frm1700:txtPg2Pt6I4SubtotalC"), 3_000.0);
        // Item 4 now reads OTHERS: its employer is changed in row 4_1.
        let item4 = fill(
            "1700",
            &folded["draft"],
            json!({"frm1700:txtPg2I4PartVIEmployerName1": "Renamed"}),
        );
        assert!(
            item4["rejected"]
                .get("frm1700:txtPg2I4PartVIEmployerName1")
                .is_some()
        );
        // Clearing row 4_2 deletes it and unfolds the schedule.
        let cleared = fill(
            "1700",
            &folded["draft"],
            json!({
                "frm1700:txtPg2I4_2PartVIEmployerName1": "",
                "frm1700:txtPg2ISched1c_4_2REG": "",
            }),
        );
        assert_eq!(cleared["draft"]["employers"].as_array().unwrap().len(), 4);
        assert_eq!(
            cleared["values"]["frm1700:txtPg2I4PartVIEmployerName1"],
            "FOURTH"
        );
    }

    #[test]
    fn atc_1601eq_rows_follow_the_popup() {
        setup();
        let form = schema_entry("1601EQ").unwrap();
        let items: Vec<&Value> = form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["items"].as_array().unwrap())
            .collect();
        let more = items
            .iter()
            .find(|it| it["keys"][0][0] == "frm1601EQ:txtAtcCd7")
            .expect("rows 7-30 table");
        assert_eq!(
            (more["rows"].clone(), more["start"].clone()),
            (json!(24), json!(7))
        );
        assert_eq!(more["cols"][0]["t"], "sel");
        let printed = items
            .iter()
            .find(|it| it["keys"][0][0] == "frm1601EQ:txtAtcCd1")
            .expect("printed rows table");
        assert_eq!(printed["cols"][0]["t"], "sel");

        let opened = open("1601EQ", 3);
        assert!(opened["locks"].get("frm1601EQ:txtAtcCd1").is_none());
        let filled = fill(
            "1601EQ",
            &opened["draft"],
            json!({
                "frm1601EQ:optWithheld:Y": "true",
                "frm1601EQ:optCategory:P": "true",
                "frm1601EQ:txtAtcCd1": "WI020",
                "frm1601EQ:txtAtcCd2": "WI010",
                "frm1601EQ:txtTaxBase1": "1000",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        let codes: Vec<&str> = filled["draft"]["schedule"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["atc_code"].as_str().unwrap())
            .collect();
        // Popup order: WI010 before WI020.
        assert_eq!(codes, ["WI010", "WI020"]);
        assert!(
            filled["options"]["frm1601EQ:txtAtcCd8"]
                .as_array()
                .is_some_and(|o| !o.is_empty())
        );
        let dup = fill(
            "1601EQ",
            &filled["draft"],
            json!({"frm1601EQ:txtAtcCd3": "WI010"}),
        );
        assert!(dup["rejected"].get("frm1601EQ:txtAtcCd3").is_some());
        save("1601EQ", &filled["draft"]);
        let reopened = open("1601EQ", 3);
        assert_eq!(reopened["values"]["frm1601EQ:txtAtcCd1"], "WI010");
        let cleared = fill(
            "1601EQ",
            &reopened["draft"],
            json!({"frm1601EQ:txtAtcCd1": ""}),
        );
        assert_eq!(cleared["draft"]["schedule"].as_array().unwrap().len(), 1);
    }

    // ---------------------------------------------------------------
    // PR 2: the Q3 withholding remittances (1601EQ, 1601FQ, 1602Q, 1603Q).

    /// `(code, frozen sheet slug)` of the four forms.
    const Q3_FORMS: [(&str, &str); 4] = [
        ("1601EQ", "1601eq-2019"),
        ("1601FQ", "1601-fq-2020"),
        ("1602Q", "1602q-2019"),
        ("1603Q", "1603q-2018"),
    ];

    fn q3_writer_cells(slug: &str) -> Value {
        let path = format!(
            "{}/../../html-frozen/{slug}/writer-cells.json",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_str(&std::fs::read_to_string(&path).expect("writer-cells"))
            .expect("writer-cells json")
    }

    /// The frozen sheet's printed words, one space between text runs.
    fn q3_sheet_text(slug: &str) -> String {
        let path = format!(
            "{}/../../html-frozen/{slug}/index.html",
            env!("CARGO_MANIFEST_DIR")
        );
        let html = std::fs::read_to_string(&path).expect("frozen sheet");
        let mut text = String::new();
        let mut tag = false;
        for c in html.chars() {
            match c {
                '<' => {
                    tag = true;
                    text.push(' ');
                }
                '>' => tag = false,
                _ if !tag => text.push(c),
                _ => {}
            }
        }
        text.replace("&amp;", "&")
            .replace('\u{2019}', "'")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Every drawn field of a form: `(part name, item no, item label, field)`.
    fn q3_drawn(code: &str) -> Vec<(String, String, String, Value)> {
        let form = schema_entry(code).unwrap();
        let mut out = Vec::new();
        for part in form["parts"].as_array().unwrap() {
            for item in part["items"].as_array().unwrap() {
                for field in item["f"].as_array().into_iter().flatten() {
                    if field["t"] != "hidden" {
                        out.push((
                            part["n"].as_str().unwrap().to_string(),
                            item["no"].as_str().unwrap_or("").to_string(),
                            item["l"].as_str().unwrap_or("").to_string(),
                            field.clone(),
                        ));
                    }
                }
            }
        }
        out
    }

    /// The table holding `key`: `(part name, table)`.
    fn q3_table(code: &str, key: &str) -> Option<(String, Value)> {
        let form = schema_entry(code).unwrap();
        form["parts"].as_array().unwrap().iter().find_map(|part| {
            part["items"].as_array().unwrap().iter().find_map(|item| {
                item["keys"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|row| row.as_array().into_iter().flatten())
                    .any(|k| k == key)
                    .then(|| (part["n"].as_str().unwrap().to_string(), item.clone()))
            })
        })
    }

    /// R3: every box the sheet prints with an item number sits under that
    /// item on the page, and each quarter option reads as printed. The
    /// oracle is html-frozen/<slug>/writer-cells.json's printed captions.
    #[test]
    fn q3_withholding_boxes_sit_under_their_printed_item_numbers() {
        // writer-cells prints item 12 for 1603Q's Item 13 radios, whose
        // printed number on the sheet is 13 (the text layer reads "13 13A If
        // yes, specify Yes No Special Law ..."; checked below).
        const CAPTION_SLIPS: [&str; 2] = ["frm1603Q:SpecialTax_1", "frm1603Q:SpecialTax_2"];
        let number = regex_lite_number;
        for (code, slug) in Q3_FORMS {
            let drawn = q3_drawn(code);
            let cells = q3_writer_cells(slug);
            let mut checked = 0;
            for join in ["joins", "money_joins", "xbox_joins"]
                .iter()
                .flat_map(|list| cells[*list].as_array().unwrap())
            {
                let key = join["writer_key"].as_str().unwrap();
                let printed = join["printed"].as_str().unwrap();
                let Some(no) = number(printed) else {
                    continue;
                };
                let Some((_, item_no, _, field)) = drawn.iter().find(|(_, _, _, f)| f["k"] == key)
                else {
                    continue;
                };
                let expected = if CAPTION_SLIPS.contains(&key) {
                    "13".to_string()
                } else {
                    no
                };
                assert_eq!(item_no, &expected, "{code} {key} prints at {printed:?}");
                if let Some(option) = printed.strip_prefix("2 Quarter") {
                    let option = option.trim_start_matches(':').trim();
                    assert_eq!(field["l"], option, "{code} {key}");
                }
                checked += 1;
            }
            assert!(checked >= 20, "{code}: {checked} boxes checked");
        }
        let sheet = q3_sheet_text("1603q-2018");
        assert!(
            sheet
                .contains("13 13A If yes, specify Yes No Special Law or International Tax Treaty?")
        );
    }

    /// The printed item number a writer-cells caption starts with (`9A`).
    fn regex_lite_number(printed: &str) -> Option<String> {
        let head = printed.split_whitespace().next()?;
        let digits = head.trim_end_matches(|c: char| c.is_ascii_uppercase());
        (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) && head.len() <= 3)
            .then(|| head.to_string())
    }

    /// R3: the official program's ATC popup slots (1601EQ AtcCode1..111,
    /// 1601FQ AtcCd1..41) and the later pages' header copies are not drawn;
    /// the print still writes them from the draft (writer-cells' page 2
    /// header joins), so nothing printed is lost.
    #[test]
    fn q3_withholding_draws_no_popup_slot_and_no_header_copy() {
        setup();
        let hidden = |code: &str, key: &str| {
            q3_drawn(code).iter().all(|(_, _, _, f)| f["k"] != key)
                && schema_keys(code).contains(key)
        };
        for n in 1..=111 {
            assert!(
                hidden("1601EQ", &format!("AtcCode{n}")),
                "1601EQ AtcCode{n}"
            );
        }
        for n in 1..=41 {
            assert!(hidden("1601FQ", &format!("AtcCd{n}")), "1601FQ AtcCd{n}");
        }
        let copies: [(&str, &[&str]); 3] = [
            (
                "1601FQ",
                &[
                    "frm1601FQ:txtPg2TIN1",
                    "frm1601FQ:txtPg2TIN2",
                    "frm1601FQ:txtPg2TIN3",
                    "frm1601FQ:txtPg2BranchCode",
                    "frm1601FQ:txtPg2TaxpayerName",
                ],
            ),
            (
                "1602Q",
                &[
                    "frm1602Q:txtPage2TIN",
                    "frm1602Q:txtPage2Agent",
                    "frm1602Q:txtPage3TIN",
                    "frm1602Q:txtPage3Agent",
                ],
            ),
            (
                "1603Q",
                &[
                    "frm1603Q:txtPg2TIN1",
                    "frm1603Q:txtPg2TIN2",
                    "frm1603Q:txtPg2TIN3",
                    "frm1603Q:txtPg2BranchCode",
                    "frm1603Q:txtPg2TaxpayerName",
                ],
            ),
        ];
        for (code, keys) in copies {
            for key in keys {
                assert!(hidden(code, key), "{code} {key}");
            }
            // No drawn box outside Part I is a TIN part (R5.1).
            for (part, _, _, field) in q3_drawn(code) {
                let key = field["k"].as_str().unwrap();
                assert!(
                    part.starts_with("Part I ") || !key.contains("TIN"),
                    "{code}: {key} in {part}"
                );
            }
            let kind = kind_of(code).unwrap();
            let opened = open(code, 3);
            let map = with_database(|db| print_map(db, kind, &opened["draft"]))
                .unwrap()
                .0;
            let slug = Q3_FORMS.iter().find(|(c, _)| *c == code).unwrap().1;
            let cells = q3_writer_cells(slug);
            for join in cells["joins"].as_array().unwrap() {
                let key = join["writer_key"].as_str().unwrap();
                let printed = join["printed"].as_str().unwrap();
                if printed.starts_with("Page 2")
                    || printed.ends_with("(page 2)")
                    || printed.ends_with("(page 3)")
                    || key == "derived:tin_digits"
                {
                    assert!(
                        !map.get(key).map_or("", String::as_str).trim().is_empty(),
                        "{code}: the print still writes {key}"
                    );
                }
            }
        }
    }

    /// R3 (1601EQ manual-1): item 24 Other Payments Made is shown between
    /// 23 and 25 with its printed caption and a note, and has no box: the
    /// official program has none (the layout's txtTax24-30 print at items
    /// 25-31, writer-cells' rule). Part II runs 19 to 31 with no gap.
    #[test]
    fn form_1601eq_item_24_is_shown_with_its_printed_caption() {
        let form = schema_entry("1601EQ").unwrap();
        let part = form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["n"] == "Part II · Computation of Tax")
            .unwrap();
        let numbers: Vec<&str> = part["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|it| it["no"].as_str())
            .filter(|no| !no.is_empty())
            .collect();
        let expected: Vec<String> = std::iter::once("13".to_string())
            .chain((19..=31).map(|n| n.to_string()))
            .collect();
        assert_eq!(numbers, expected);
        let item = part["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|it| it["no"] == "24")
            .unwrap();
        assert_eq!(item["f"], json!([]));
        assert!(item["note"].as_str().unwrap().contains("no box"));
        let sheet = q3_sheet_text("1601eq-2019");
        assert!(sheet.contains("24 Other Payments Made (please attach proof of payments"));
        assert!(
            item["l"]
                .as_str()
                .unwrap()
                .starts_with("Other Payments Made (please attach proof of payments")
        );
        let rule = q3_writer_cells("1601eq-2019")["rule"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(rule.contains("adds 'Other Payments Made' at item 24"));
    }

    /// R3: Line of Business, which these sheets do not print (writer-cells
    /// has no join for it; 1601FQ's and 1603Q's list it as not on the paper
    /// form), is in "Not on the printed sheet", not among the numbered items.
    #[test]
    fn q3_withholding_line_of_business_is_not_on_the_printed_sheet() {
        for (code, slug, key) in [
            ("1601EQ", "1601eq-2019", "frm1601EQ:txtLineBus"),
            ("1601FQ", "1601-fq-2020", "frm1601FQ:txtLineBus"),
            ("1603Q", "1603q-2018", "frm1603Q:txtLineBus"),
        ] {
            let cells = q3_writer_cells(slug);
            let joined = ["joins", "money_joins", "xbox_joins"]
                .iter()
                .flat_map(|list| cells[*list].as_array().unwrap())
                .any(|join| join["writer_key"] == key);
            assert!(!joined, "{code}: the sheet prints no {key}");
            let (part, no, label, _) = q3_drawn(code)
                .into_iter()
                .find(|(_, _, _, f)| f["k"] == key)
                .unwrap();
            assert_eq!(part, "Not on the printed sheet", "{code}");
            assert_eq!(no, "", "{code}");
            assert!(
                label.to_lowercase().contains("line of business"),
                "{code}: {label}"
            );
        }
    }

    /// R3: the labels the findings named read as printed (a hand list from
    /// the frozen sheets, checked against their text): 1601FQ item 9 and
    /// item 23, 1602Q items 18 and 19, 1603Q items 9 and 16, and no item
    /// named after its own row ("Row 1") or a key.
    #[test]
    fn q3_withholding_labels_read_as_printed() {
        let label = |code: &str, no: &str| {
            q3_drawn(code)
                .into_iter()
                .find(|(_, n, _, _)| n == no)
                .map(|(_, _, l, _)| l)
                .unwrap_or_else(|| panic!("{code} item {no}"))
        };
        assert_eq!(label("1601FQ", "9"), "Registered Address");
        assert_eq!(
            label("1601FQ", "23"),
            "Less: Remittances Made: 1st Month of the Quarter"
        );
        assert_eq!(label("1601FQ", "13A"), "If yes, specify");
        assert_eq!(
            label("1602Q", "18"),
            "Less: Remittances Made: 1st Month of the Quarter"
        );
        assert_eq!(label("1602Q", "19"), "2nd Month of the Quarter");
        assert_eq!(label("1603Q", "9"), "Registered Address");
        assert_eq!(label("1601EQ", "11"), "Category of Withholding Agent");
        // The sheets print the ordinal's "st" as a superscript run.
        for (slug, printed) in [
            ("1601-fq-2020", "9 Registered Address"),
            ("1601-fq-2020", "Less: Remittances Made: 1"),
            (
                "1602q-2019",
                "st 18 Less: Remittances Made: 1 Month of the Quarter",
            ),
            ("1603q-2018", "9 Registered Address"),
        ] {
            assert!(q3_sheet_text(slug).contains(printed), "{slug}: {printed}");
        }
        // 13A lists the reliefs by name; its official blank 0 (Item 13 not
        // Yes, writer-cells not_joined "0 none, 1 special rate, 2 treaty, 3
        // both") is no choice, so the page shows Choose... for it.
        for (code, key) in [
            ("1601FQ", "frm1601FQ:drpSpecialTax"),
            ("1602Q", "frm1602Q:lstSpecialTax"),
        ] {
            let field = q3_drawn(code)
                .into_iter()
                .find(|(_, _, _, f)| f["k"] == key)
                .unwrap()
                .3;
            assert_eq!(field["t"], "sel", "{key}");
            assert_eq!(
                field["o"],
                json!([
                    {"value": "1", "label": "Special Rate"},
                    {"value": "2", "label": "International Tax Treaty"},
                    {"value": "3", "label": "Both"}
                ]),
                "{key}"
            );
        }
        // 1602Q item 28's options are the printed ones (writer-cells
        // xbox_joins "If over-remittance: <option>").
        let cells = q3_writer_cells("1602q-2019");
        for join in cells["xbox_joins"].as_array().unwrap() {
            let printed = join["printed"].as_str().unwrap();
            if let Some(option) = printed.strip_prefix("If over-remittance: ") {
                let key = join["writer_key"].as_str().unwrap();
                let field = q3_drawn("1602Q")
                    .into_iter()
                    .find(|(_, _, _, f)| f["k"] == key)
                    .unwrap()
                    .3;
                assert!(
                    option.starts_with(field["l"].as_str().unwrap()),
                    "{key}: {option}"
                );
            }
        }
        let sixteen: Vec<String> = q3_drawn("1603Q")
            .into_iter()
            .filter(|(_, no, _, _)| no == "16")
            .map(|(_, _, _, f)| f["l"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(sixteen, ["Specify", "Amount"]);
        for (code, _) in Q3_FORMS {
            for (_, no, item_label, field) in q3_drawn(code) {
                assert!(
                    !item_label.starts_with("Row "),
                    "{code} item {no}: {item_label}"
                );
                let field_label = field["l"].as_str().unwrap_or("");
                assert!(
                    !field_label.contains("selection") && !field_label.contains("printed item"),
                    "{code} {}: {field_label}",
                    field["k"]
                );
            }
        }
    }

    /// R3 (1601FQ manual-0): Part II's ATC rows 14-19 are one table at the
    /// top of Part II (not loose boxes in Part I); a row's ATC is chosen
    /// from the category's popup and its tax base typed; rate and tax
    /// withheld follow (Form1601FqDraft). Rows keep popup order, an ATC
    /// appears once, Item 11 and Item 4 "No" clear the rows as the official
    /// handlers do, rows 7 on are the attachment's table, and the field map
    /// and the print carry what the page shows.
    #[test]
    fn form_1601fq_part_ii_rows_are_chosen_on_the_page_and_print() {
        use bir_core::forms::form_1601fq::FORM_1601FQ_PRIVATE_ATCS as PRIVATE;
        setup();
        let (part, printed) = q3_table("1601FQ", "frm1601FQ:txtAtcCode1").unwrap();
        assert_eq!(part, "Part II · Computation of Tax");
        assert_eq!(
            (printed["no"].clone(), printed["start"].clone()),
            (json!("14"), json!(14))
        );
        assert_eq!(printed["rows"], 6);
        assert_eq!(printed["cols"][0]["t"], "sel");
        let (part, more) = q3_table("1601FQ", "frm1601FQ:txtAtcCode7").unwrap();
        assert_eq!(
            part,
            "Additional ATC rows (attachment; the sheet prints six)"
        );
        assert_eq!(
            (more["rows"].clone(), more["start"].clone()),
            (json!(35), json!(7))
        );
        assert!(
            q3_drawn("1601FQ")
                .iter()
                .all(|(_, _, _, f)| !f["k"].as_str().unwrap().contains("txtAtcCode"))
        );

        let opened = open("1601FQ", 3);
        for n in 1..=6 {
            assert!(
                opened["locks"]
                    .get(format!("frm1601FQ:txtAtcCode{n}"))
                    .is_none()
            );
            assert!(
                opened["locks"]
                    .get(format!("frm1601FQ:txtTaxBase{n}"))
                    .is_none()
            );
            assert_eq!(
                opened["waits"][format!("frm1601FQ:txtTaxRate{n}")],
                rows_withholding::RATE_WAITS
            );
        }
        let answered = fill(
            "1601FQ",
            &opened["draft"],
            json!({"frm1601FQ:TaxWithheld_1": "true", "frm1601FQ:TaxWithheld_2": "false", "frm1601FQ:CatAgent_P": "true", "frm1601FQ:CatAgent_G": "false"}),
        );
        assert_eq!(answered["rejected"], json!({}));
        let filled = fill(
            "1601FQ",
            &answered["draft"],
            json!({
                "frm1601FQ:txtAtcCode1": "catalog:3",
                "frm1601FQ:txtAtcCode2": "catalog:0",
                "frm1601FQ:txtTaxBase2": "1000",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        // Popup order: entry 0 before entry 3; the base followed its row.
        let rows: Vec<(u64, f64)> = filled["draft"]["schedule"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                (
                    r["popup_index"].as_u64().unwrap(),
                    r["tax_base"].as_f64().unwrap(),
                )
            })
            .collect();
        assert_eq!(rows, [(0, 0.0), (3, 1000.0)]);
        let values = &filled["values"];
        assert_eq!(values["frm1601FQ:txtAtcCode1"], PRIVATE[0].code);
        assert_eq!(values["frm1601FQ:txtAtcCode2"], PRIVATE[3].code);
        assert_eq!(values["frm1601FQ:txtTaxBase2"], "1,000.00");
        assert_eq!(values["frm1601FQ:txtTaxRate2"], PRIVATE[3].rate_text);
        let withheld = (1000.0 * PRIVATE[3].rate() / 100.0 * 100.0).round() / 100.0;
        assert_eq!(amount(values, "frm1601FQ:txtTaxbeWithHeld2"), withheld);
        assert_eq!(amount(values, "frm1601FQ:txtTax20"), withheld);
        let selected: Vec<&str> = filled["options"]["frm1601FQ:txtAtcCode2"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["selected"] == true)
            .map(|o| o["value"].as_str().unwrap())
            .collect();
        assert_eq!(selected, ["catalog:3"]);
        let map = with_database(|db| print_map(db, kind_of("1601FQ")?, &filled["draft"]))
            .unwrap()
            .0;
        for key in [
            "frm1601FQ:txtAtcCode2",
            "frm1601FQ:txtTaxBase2",
            "frm1601FQ:txtTaxbeWithHeld2",
        ] {
            assert_eq!(map[key], values[key].as_str().unwrap(), "{key}");
        }
        let dup = fill(
            "1601FQ",
            &filled["draft"],
            json!({"frm1601FQ:txtAtcCode3": "catalog:0"}),
        );
        assert!(dup["rejected"].get("frm1601FQ:txtAtcCode3").is_some());
        let early = fill(
            "1601FQ",
            &filled["draft"],
            json!({"frm1601FQ:txtTaxBase5": "10"}),
        );
        assert!(early["rejected"].get("frm1601FQ:txtTaxBase5").is_some());
        // A changed ATC keeps its row's base.
        let changed = fill(
            "1601FQ",
            &filled["draft"],
            json!({"frm1601FQ:txtAtcCode2": "catalog:5"}),
        );
        assert_eq!(changed["draft"]["schedule"][1]["tax_base"], 1000.0);
        assert_eq!(changed["values"]["frm1601FQ:txtAtcCode2"], PRIVATE[5].code);
        save("1601FQ", &changed["draft"]);
        let reopened = open("1601FQ", 3);
        assert_eq!(reopened["values"]["frm1601FQ:txtAtcCode2"], PRIVATE[5].code);
        // Blank unticks; the rows close up.
        let cleared = fill(
            "1601FQ",
            &reopened["draft"],
            json!({"frm1601FQ:txtAtcCode1": ""}),
        );
        assert_eq!(cleared["draft"]["schedule"].as_array().unwrap().len(), 1);
        assert_eq!(cleared["values"]["frm1601FQ:txtAtcCode1"], PRIVATE[5].code);
        // The attachment rows: a seventh ATC lands on row 7.
        let mut seven = reopened["draft"].clone();
        for n in 3..=7 {
            seven = fill(
                "1601FQ",
                &seven,
                json!({ format!("frm1601FQ:txtAtcCode{n}"): format!("catalog:{}", 10 + n) }),
            )["draft"]
                .clone();
        }
        let seven = fill("1601FQ", &seven, json!({}));
        assert_eq!(seven["values"]["frm1601FQ:txtAtcCode7"], PRIVATE[17].code);
        // Item 11 draws another popup list, Item 4 "No" closes Part II.
        let government = fill(
            "1601FQ",
            &seven["draft"],
            json!({"frm1601FQ:CatAgent_G": "true", "frm1601FQ:CatAgent_P": "false"}),
        );
        assert_eq!(government["draft"]["schedule"], json!([]));
        assert_eq!(government["draft"]["category"], "government");
        let no = fill(
            "1601FQ",
            &seven["draft"],
            json!({"frm1601FQ:TaxWithheld_2": "true", "frm1601FQ:TaxWithheld_1": "false"}),
        );
        assert_eq!(no["draft"]["schedule"], json!([]));
        assert_eq!(no["values"]["frm1601FQ:TaxWithheld_2"], "true");
    }

    /// R8 (1601FQ R8.0, manual-4) and R3: items 23-25 are typed, and the
    /// computed surcharge, interest and compromise open with one Edit
    /// (penalties_are_computed_and_one_edit_overrides_all_three_on_every_form
    /// covers the Edit); items 26-27 and 31-32 follow, in the field map.
    #[test]
    fn form_1601fq_remittances_are_typed_and_the_totals_follow() {
        setup();
        let opened = open("1601FQ", 3);
        for key in [
            "frm1601FQ:txtTax23",
            "frm1601FQ:txtTax24",
            "frm1601FQ:txtTax25",
        ] {
            assert!(opened["locks"].get(key).is_none(), "{key}");
        }
        let amended = fill(
            "1601FQ",
            &opened["draft"],
            json!({"frm1601FQ:AmendedRtn_1": "true", "frm1601FQ:AmendedRtn_2": "false"}),
        );
        let filled = fill(
            "1601FQ",
            &amended["draft"],
            json!({"frm1601FQ:txtTax23": "100", "frm1601FQ:txtTax24": "200", "frm1601FQ:txtTax25": "50"}),
        );
        assert_eq!(filled["rejected"], json!({}));
        let map = agent::field_map(kind_of("1601FQ").unwrap(), &filled["draft"]).unwrap();
        assert_eq!(map["frm1601FQ:txtTax23"], "100.00");
        assert_eq!(map["frm1601FQ:txtTax24"], "200.00");
        assert_eq!(map["frm1601FQ:txtTax25"], "50.00");
        assert_eq!(map["frm1601FQ:txtTax26"], "350.00");
        assert_eq!(
            agent::parse_amount(&map["frm1601FQ:txtTax27"]),
            Some(-350.0)
        );
        let penalties = opened["penalties"].as_array().unwrap();
        assert_eq!(penalties.len(), 1);
        assert_eq!(
            strings(&penalties[0]["keys"]),
            BTreeSet::from(
                [
                    "frm1601FQ:txtTax28",
                    "frm1601FQ:txtTax29",
                    "frm1601FQ:txtTax30"
                ]
                .map(String::from)
            )
        );
    }

    /// R3, preview: Item 13 is answered on the page. 1601FQ: Yes opens
    /// Schedule 1 and 13A (set_tax_relief), a 13A relief answers Yes, No
    /// closes them; 1603Q: Yes opens 13A blank, No closes it; 1602Q: No
    /// clears Schedule 2 (set_availing_tax_relief). Page and print agree.
    #[test]
    fn q3_withholding_item_13_is_answered_on_the_page_and_prints() {
        setup();
        let printed = |code: &str, draft: &Value| {
            with_database(|db| print_map(db, kind_of(code)?, draft))
                .unwrap()
                .0
        };
        // 1601FQ
        let opened = open("1601FQ", 3);
        for key in [
            "frm1601FQ:SpecialTax_1",
            "frm1601FQ:SpecialTax_2",
            "frm1601FQ:drpSpecialTax",
        ] {
            assert!(opened["locks"].get(key).is_none(), "{key}");
        }
        let yes = fill(
            "1601FQ",
            &opened["draft"],
            json!({"frm1601FQ:SpecialTax_1": "true", "frm1601FQ:SpecialTax_2": "false"}),
        );
        assert_eq!(yes["rejected"], json!({}));
        assert_eq!(yes["values"]["frm1601FQ:SpecialTax_1"], "true");
        assert_eq!(yes["values"]["frm1601FQ:drpSpecialTax"], "1");
        assert_eq!(yes["values"]["drpTreatyCode0"], "NA");
        let both = fill(
            "1601FQ",
            &yes["draft"],
            json!({"frm1601FQ:drpSpecialTax": "3"}),
        );
        assert_eq!(both["values"]["frm1601FQ:drpSpecialTax"], "3");
        let map = printed("1601FQ", &both["draft"]);
        for key in [
            "frm1601FQ:SpecialTax_1",
            "frm1601FQ:SpecialTax_2",
            "frm1601FQ:drpSpecialTax",
        ] {
            assert_eq!(map[key], both["values"][key].as_str().unwrap(), "{key}");
        }
        // No with a typed Schedule 1 row: the row goes, and the host says
        // so (the page asks first and offers Undo).
        let typed = fill(
            "1601FQ",
            &both["draft"],
            json!({"drpATCCode0": "WI330", "txtAmtIncomePay0": "1000"}),
        );
        assert_eq!(typed["rejected"], json!({}));
        assert_eq!(typed["removes"], Value::Null);
        let no = fill(
            "1601FQ",
            &typed["draft"],
            json!({"frm1601FQ:SpecialTax_2": "true", "frm1601FQ:SpecialTax_1": "false"}),
        );
        assert_eq!(no["values"]["frm1601FQ:SpecialTax_2"], "true");
        assert_eq!(no["draft"]["schedule1"], json!([]));
        assert_eq!(
            no["removes"]["message"],
            "Warning: pressing OK will clear all values in Schedule 1."
        );
        assert_eq!(no["removes"]["done"], "Cleared all values in Schedule 1");
        // With nothing typed, No asks nothing.
        let untyped = fill(
            "1601FQ",
            &both["draft"],
            json!({"frm1601FQ:SpecialTax_2": "true", "frm1601FQ:SpecialTax_1": "false"}),
        );
        assert_eq!(untyped["removes"], Value::Null);
        let from_13a = fill(
            "1601FQ",
            &opened["draft"],
            json!({"frm1601FQ:drpSpecialTax": "2"}),
        );
        assert_eq!(from_13a["values"]["frm1601FQ:SpecialTax_1"], "true");
        // 1603Q
        let opened = open("1603Q", 3);
        assert!(opened["locks"].get("frm1603Q:SpecialTax_1").is_none());
        let yes = fill(
            "1603Q",
            &opened["draft"],
            json!({"frm1603Q:SpecialTax_1": "true", "frm1603Q:SpecialTax_2": "false"}),
        );
        assert_eq!(yes["rejected"], json!({}));
        assert_eq!(yes["values"]["frm1603Q:SpecialTax_1"], "true");
        assert_eq!(yes["draft"]["tax_relief"], "unspecified");
        let map = printed("1603Q", &yes["draft"]);
        assert_eq!(map["frm1603Q:SpecialTax_1"], "true");
        let no = fill(
            "1603Q",
            &yes["draft"],
            json!({"frm1603Q:SpecialTax_2": "true", "frm1603Q:SpecialTax_1": "false"}),
        );
        assert_eq!(no["draft"]["tax_relief"], Value::Null);
        assert_eq!(no["values"]["frm1603Q:SpecialTax_2"], "true");
        // 1602Q
        let opened = open("1602Q", 3);
        let yes = fill(
            "1602Q",
            &opened["draft"],
            json!({"frm1602Q:OptSpecialTax1": "true", "frm1602Q:OptSpecialTax2": "false"}),
        );
        let typed = fill(
            "1602Q",
            &yes["draft"],
            json!({"frm1602Q:lstSpecialTax": "2", "frm1602Q:txtSched2ATC1": "WI330", "frm1602Q:txtSched2Interest1": "1000"}),
        );
        assert_eq!(typed["rejected"], json!({}));
        assert_eq!(typed["values"]["frm1602Q:txtSched2Interest1"], "1,000.00");
        let no = fill(
            "1602Q",
            &typed["draft"],
            json!({"frm1602Q:OptSpecialTax2": "true", "frm1602Q:OptSpecialTax1": "false"}),
        );
        assert_eq!(no["values"]["frm1602Q:txtSched2Interest1"], "0.00");
        assert_eq!(no["values"]["frm1602Q:txtSched2ATC1"], "");
        assert_eq!(no["values"]["frm1602Q:lstSpecialTax"], "0");
        assert_eq!(
            no["removes"]["message"],
            "Changing item 13 to No removes the 1 Schedule 2 row you typed. Continue?"
        );
        // Closed, a Schedule 2 box refuses what is written to it.
        let refused = fill(
            "1602Q",
            &no["draft"],
            json!({"frm1602Q:txtSched2Interest1": "500"}),
        );
        assert_eq!(
            refused["rejected"]["frm1602Q:txtSched2Interest1"],
            rows_withholding::ANSWER_13_FIRST
        );
        assert_eq!(refused["values"]["frm1602Q:txtSched2Interest1"], "0.00");
        // Open, 13A's Choose... is Item 13 Yes with no relief named yet.
        let blank = fill(
            "1602Q",
            &typed["draft"],
            json!({"frm1602Q:lstSpecialTax": ""}),
        );
        assert_eq!(blank["rejected"], json!({}));
        assert_eq!(blank["draft"]["tax_relief"], "unspecified");
        assert_eq!(blank["draft"]["availing_tax_relief"], true);
    }

    /// preview: the boxes the findings saw printed as a constant follow the
    /// draft: each quarter's boxes (the return's period) and 1601FQ's
    /// Schedule 1 Nature of Income Payment show on the page what the print
    /// prints, for every quarter.
    #[test]
    fn q3_withholding_page_and_print_agree_on_the_period_boxes() {
        setup();
        let keys: [(&str, Vec<String>); 4] = [
            (
                "1601EQ",
                (1..=4)
                    .map(|q| format!("frm1601EQ:optQuarter:{q}"))
                    .collect(),
            ),
            (
                "1601FQ",
                (1..=4)
                    .map(|q| format!("frm1601FQ:OptQuarter{q}"))
                    .chain((0..5).map(|i| format!("txtNatIncPayment{i}")))
                    .chain([
                        "frm1601FQ:SpecialTax_1".into(),
                        "frm1601FQ:SpecialTax_2".into(),
                    ])
                    .collect(),
            ),
            (
                "1602Q",
                (1..=4).map(|q| format!("frm1602Q:qtr_{q}")).collect(),
            ),
            (
                "1603Q",
                (1..=4)
                    .map(|q| format!("frm1603Q:optQuarter{q}"))
                    .chain([
                        "frm1603Q:SpecialTax_1".into(),
                        "frm1603Q:SpecialTax_2".into(),
                    ])
                    .collect(),
            ),
        ];
        for (code, keys) in keys {
            let kind = kind_of(code).unwrap();
            for quarter in 1..=4 {
                let opened = open(code, quarter);
                let map = with_database(|db| print_map(db, kind, &opened["draft"]))
                    .unwrap()
                    .0;
                for key in &keys {
                    assert_eq!(
                        opened["values"][key].as_str().unwrap_or(""),
                        map.get(key).map_or("", String::as_str),
                        "{code} Q{quarter} {key}"
                    );
                }
                let ticked: Vec<&String> = keys
                    .iter()
                    .filter(|k| k.contains("uarter") || k.contains("qtr_"))
                    .filter(|k| opened["values"][k.as_str()] == "true")
                    .collect();
                assert_eq!(ticked.len(), 1, "{code} Q{quarter}");
                assert!(
                    ticked[0].ends_with(&quarter.to_string()),
                    "{code} Q{quarter}"
                );
            }
        }
    }

    /// R3: the schedules are tables of their printed columns in their own
    /// parts: 1603Q Schedule I (none of its cells left in item 4 or a loose
    /// group, its preprinted recipients as row captions, the total item 3),
    /// 1601FQ Schedule 1 (rows 1-5, the total) and 1602Q Schedules 2 and 3.
    #[test]
    fn q3_withholding_schedules_are_tables_of_their_printed_columns() {
        let (part, table) = q3_table("1603Q", "frm1603Q:Sched1:txtValue1").unwrap();
        assert_eq!(part, "Part IV · Schedule 1 – Computation of Tax");
        assert_eq!(table["rows"], 2);
        assert_eq!(
            table["keys"][1],
            json!([
                "frm1603Q:Sched1:txtATC2",
                "frm1603Q:Sched1:txtValue2",
                "frm1603Q:Sched1:txtDivisor2",
                "frm1603Q:Sched1:txtTaxBase2",
                "frm1603Q:Sched1:txtTaxRate2",
                "frm1603Q:Sched1:txtTaxWithheld2"
            ])
        );
        let sheet = q3_sheet_text("1603q-2018");
        for (row, label) in table["row_labels"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            let label = label.as_str().unwrap();
            // Row 1's caption wraps around the printed row number and ATC.
            let start = label.split(" or Business").next().unwrap();
            assert!(sheet.contains(start), "row {row}: {label}");
        }
        let item4: Vec<String> = q3_drawn("1603Q")
            .into_iter()
            .filter(|(_, no, _, _)| no == "4")
            .map(|(_, _, _, f)| f["k"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(item4, ["frm1603Q:TaxWithheld_1", "frm1603Q:TaxWithheld_2"]);
        assert!(
            q3_drawn("1603Q").iter().all(|(_, _, _, f)| !f["k"]
                .as_str()
                .unwrap()
                .contains("Sched1:")
                || f["k"] == "frm1603Q:Sched1:txtTotalTax")
        );
        let total = q3_drawn("1603Q")
            .into_iter()
            .find(|(_, _, _, f)| f["k"] == "frm1603Q:Sched1:txtTotalTax")
            .unwrap();
        assert_eq!(
            (total.0.as_str(), total.1.as_str()),
            ("Part IV · Schedule 1 – Computation of Tax", "3")
        );

        let (part, table) = q3_table("1601FQ", "drpTreatyCode0").unwrap();
        assert_eq!(
            part,
            "Part IV · Schedule 1 – Details of Final Tax Based on Tax Treaty Rates"
        );
        assert_eq!(table["rows"], 5);
        assert_eq!(table["keys"][4][5], "txtReqWithheld4");
        for (code, cell, rows, cols) in [
            ("1602Q", "frm1602Q:txtSched2TreatyCode1", 2, 5),
            ("1602Q", "frm1602Q:txtSched3IPA2", 2, 4),
        ] {
            let (_, table) = q3_table(code, cell).unwrap();
            assert_eq!(table["rows"], rows, "{cell}");
            assert_eq!(table["cols"].as_array().unwrap().len(), cols, "{cell}");
        }
    }

    /// PR 2 review (HIGH): a 1601FQ Schedule 1 ATC chosen on the page sets
    /// the row's rate from the popup entry (`set_schedule1_atc`, the
    /// official getATCdrpTaxRate), so the row's tax withheld, item 21 and
    /// item 32 count it, on the page and in the field map.
    #[test]
    fn form_1601fq_schedule_1_rate_follows_its_atc() {
        use bir_core::forms::form_1601fq::FORM_1601FQ_PRIVATE_ATCS as PRIVATE;
        setup();
        let rate = PRIVATE.iter().find(|a| a.code == "WI330").unwrap().rate();
        let opened = open("1601FQ", 3);
        let yes = fill(
            "1601FQ",
            &opened["draft"],
            json!({"frm1601FQ:SpecialTax_1": "true", "frm1601FQ:SpecialTax_2": "false"}),
        );
        let filled = fill(
            "1601FQ",
            &yes["draft"],
            json!({"drpATCCode0": "WI330", "txtAmtIncomePay0": "1000"}),
        );
        assert_eq!(filled["rejected"], json!({}));
        let withheld = 1000.0 * rate / 100.0;
        assert_eq!(amount(&filled["values"], "txtRate0"), rate);
        assert_eq!(amount(&filled["values"], "txtReqWithheld0"), withheld);
        assert_eq!(amount(&filled["values"], "frm1601FQ:txtTax21"), withheld);
        let penalties = amount(&filled["values"], "frm1601FQ:txtTax31");
        assert_eq!(
            amount(&filled["values"], "frm1601FQ:txtTax32"),
            withheld + penalties
        );
        let map = agent::field_map(kind_of("1601FQ").unwrap(), &filled["draft"]).unwrap();
        assert_eq!(agent::parse_amount(&map["txtRate0"]), Some(rate));
        assert_eq!(
            agent::parse_amount(&map["frm1601FQ:txtTax21"]),
            Some(withheld)
        );
        // An ATC before Item 13 is Yes, or off the list, is refused.
        let early = fill("1601FQ", &opened["draft"], json!({"drpATCCode0": "WI330"}));
        assert_eq!(
            early["rejected"]["drpATCCode0"],
            bir_core::forms::agent::draft_locks::schedule1_1601fq::LOCK
        );
        let wrong = fill("1601FQ", &yes["draft"], json!({"drpATCCode0": "ZZ999"}));
        assert!(wrong["rejected"].get("drpATCCode0").is_some());
        // Every row's ATC sets that row's rate.
        let mut rows = yes["draft"].clone();
        for i in 1..5 {
            rows = fill(
                "1601FQ",
                &rows,
                json!({ format!("drpATCCode{i}"): "WI330", format!("txtAmtIncomePay{i}"): "100" }),
            )["draft"]
                .clone();
        }
        let rows = fill("1601FQ", &rows, json!({}));
        for i in 1..5 {
            assert_eq!(
                amount(&rows["values"], &format!("txtRate{i}")),
                rate,
                "row {i}"
            );
            assert_eq!(
                amount(&rows["values"], &format!("txtReqWithheld{i}")),
                100.0 * rate / 100.0,
                "row {i}"
            );
        }
        // Item 11 answered: only its own list. WI202 is a private ATC.
        use bir_core::forms::form_1601fq::FORM_1601FQ_GOVERNMENT_ATCS as GOVERNMENT;
        let private_only = PRIVATE
            .iter()
            .find(|a| GOVERNMENT.iter().all(|g| g.code != a.code))
            .unwrap()
            .code;
        let government = fill(
            "1601FQ",
            &yes["draft"],
            json!({"frm1601FQ:CatAgent_G": "true", "frm1601FQ:CatAgent_P": "false"}),
        );
        let refused = fill(
            "1601FQ",
            &government["draft"],
            json!({"drpATCCode0": private_only}),
        );
        assert_eq!(
            refused["rejected"]["drpATCCode0"],
            format!("{private_only} is for private withholding agents; item 11 says Government.")
        );
        // Unanswered, the union of both lists.
        let union = fill(
            "1601FQ",
            &yes["draft"],
            json!({"drpATCCode0": private_only}),
        );
        assert_eq!(union["rejected"], json!({}));
        // A legacy draft short of Schedule 1 rows says which row is missing.
        let mut short = yes["draft"].clone();
        short["schedule1"].as_array_mut().unwrap().truncate(1);
        let missing = fill("1601FQ", &short, json!({"drpATCCode3": "WI330"}));
        assert_eq!(
            missing["rejected"]["drpATCCode3"],
            "Schedule 1 has no row 4 on this return."
        );
    }

    /// PR 2 review: 1601FQ item 25 waits for Amended Return Yes (the tracked
    /// inventory records it disabled at load, and recompute keeps it only on an
    /// amended return): off with its tag and
    /// refusing a typed amount on a return that is not amended, open once
    /// it is.
    #[test]
    fn form_1601fq_item_25_waits_for_an_amended_return() {
        setup();
        let key = "frm1601FQ:txtTax25";
        let opened = open("1601FQ", 3);
        assert_eq!(opened["off"][key], "Needs Amended Return = Yes");
        assert!(opened["locks"].get(key).is_none());
        let refused = fill("1601FQ", &opened["draft"], json!({ key: "100" }));
        assert_eq!(refused["rejected"][key], rows_withholding::AMENDED_FIRST);
        assert_eq!(refused["values"][key], "0.00");
        let amended = amended("1601FQ", &opened["draft"]);
        let checked = validated("1601FQ", &amended);
        assert!(checked["off"].get(key).is_none());
        let typed = fill("1601FQ", &amended, json!({ key: "100" }));
        assert_eq!(typed["rejected"], json!({}));
        assert_eq!(typed["values"][key], "100.00");
        // Amended Yes -> No clears it, and the host says so first.
        let not_amended = fill(
            "1601FQ",
            &typed["draft"],
            json!({"frm1601FQ:AmendedRtn_2": "true", "frm1601FQ:AmendedRtn_1": "false"}),
        );
        assert_eq!(not_amended["values"][key], "0.00");
        assert_eq!(
            not_amended["removes"]["message"],
            "Changing Amended Return to No clears item 25 (₱100.00). Continue?"
        );
        assert_eq!(not_amended["removes"]["done"], "Cleared item 25");
        // With item 25 blank, No asks nothing.
        let quiet = fill(
            "1601FQ",
            &amended,
            json!({"frm1601FQ:AmendedRtn_2": "true", "frm1601FQ:AmendedRtn_1": "false"}),
        );
        assert_eq!(quiet["removes"], Value::Null);
    }

    /// PR 2 review: a 1602Q draft saved with Schedule 2 values while Item
    /// 13 is No (a legacy one) opens with those values, faded with their
    /// tag; a write there is refused; validation names the way out (Yes
    /// keeps them, No again removes them); and No again does remove them,
    /// asking first.
    #[test]
    fn form_1602q_a_legacy_schedule_2_under_item_13_no_is_off_and_refuses_writes() {
        setup();
        let opened = open("1602Q", 3);
        let mut legacy = opened["draft"].clone();
        legacy["availing_tax_relief"] = json!(false);
        legacy["schedule2"][0]["treaty_code"] = json!("US");
        legacy["schedule2"][0]["atc_code"] = json!("WI330");
        legacy["schedule2"][0]["interest"] = json!(1000.0);
        legacy["schedule2"][0]["tax_rate"] = json!(10.0);
        let checked = validated("1602Q", &legacy);
        assert_eq!(checked["values"]["frm1602Q:txtSched2Interest1"], "1,000.00");
        for key in [
            "frm1602Q:txtSched2Interest1",
            "frm1602Q:txtSched2ATC1",
            "frm1602Q:txtSched2TreatyCode2",
            "frm1602Q:lstSpecialTax",
        ] {
            assert_eq!(checked["off"][key], "Needs item 13 = Yes", "{key}");
        }
        let refused = fill(
            "1602Q",
            &legacy,
            json!({"frm1602Q:txtSched2Interest1": "500"}),
        );
        assert_eq!(
            refused["rejected"]["frm1602Q:txtSched2Interest1"],
            rows_withholding::ANSWER_13_FIRST
        );
        assert_eq!(refused["draft"]["schedule2"], checked["draft"]["schedule2"]);
        let errors = serde_json::to_string(&checked["errors"]).unwrap();
        assert!(
            errors.contains(
                "Schedule 2 has amounts but item 13 is No. Answer item 13 Yes, or choose No again to remove them."
            ),
            "{errors}"
        );
        let again = fill(
            "1602Q",
            &legacy,
            json!({"frm1602Q:OptSpecialTax2": "true", "frm1602Q:OptSpecialTax1": "false"}),
        );
        assert_eq!(
            again["removes"]["message"],
            "Changing item 13 to No removes the 1 Schedule 2 row you typed. Continue?"
        );
        assert_eq!(again["values"]["frm1602Q:txtSched2Interest1"], "0.00");
    }

    /// PR 2 review: an answer that closes a section, or a cleared ATC whose
    /// row holds a tax base, reports the rows the filer typed that it
    /// removes (the page asks first, then offers Undo); with nothing typed
    /// it reports nothing. 1601FQ items 4, 11 and 13 and a cleared Part II
    /// ATC, 1601EQ's cleared ATC, 1602Q item 13 (in its own test).
    #[test]
    fn q3_withholding_removing_typed_rows_is_reported() {
        setup();
        let opened = open("1601FQ", 3);
        let answered = fill(
            "1601FQ",
            &opened["draft"],
            json!({"frm1601FQ:TaxWithheld_1": "true", "frm1601FQ:CatAgent_P": "true"}),
        );
        assert_eq!(answered["removes"], Value::Null);
        let chosen = fill(
            "1601FQ",
            &answered["draft"],
            json!({"frm1601FQ:txtAtcCode1": "catalog:0"}),
        );
        let based = fill(
            "1601FQ",
            &chosen["draft"],
            json!({"frm1601FQ:txtTaxBase1": "1000"}),
        );
        let message = |edits: Value, draft: &Value| {
            fill("1601FQ", draft, edits)["removes"]["message"].clone()
        };
        assert_eq!(
            message(
                json!({"frm1601FQ:TaxWithheld_2": "true", "frm1601FQ:TaxWithheld_1": "false"}),
                &based["draft"]
            ),
            "You are about to change the value to 'No'. Doing this will clear the entries in Part II and Schedule II."
        );
        assert_eq!(
            message(
                json!({"frm1601FQ:CatAgent_G": "true", "frm1601FQ:CatAgent_P": "false"}),
                &based["draft"]
            ),
            "Changing item 11 removes the 1 Part II ATC row you typed. Continue?"
        );
        assert_eq!(
            message(json!({"frm1601FQ:txtAtcCode1": ""}), &based["draft"]),
            "Clearing this ATC removes its row and its tax base of ₱1,000.00. Continue?"
        );
        // A row with only its ATC goes without asking.
        assert_eq!(
            message(json!({"frm1601FQ:txtAtcCode1": ""}), &chosen["draft"]),
            Value::Null
        );
        // The same answer with no rows asks nothing.
        assert_eq!(
            message(
                json!({"frm1601FQ:CatAgent_G": "true", "frm1601FQ:CatAgent_P": "false"}),
                &answered["draft"]
            ),
            Value::Null
        );
        assert_eq!(
            message(
                json!({"frm1601FQ:TaxWithheld_2": "true", "frm1601FQ:TaxWithheld_1": "false"}),
                &answered["draft"]
            ),
            Value::Null,
            "Item 4 No asks only when Part II has rows"
        );
        let eq = open("1601EQ", 3);
        let eq = fill(
            "1601EQ",
            &eq["draft"],
            json!({"frm1601EQ:optWithheld:Y": "true", "frm1601EQ:optCategory:P": "true", "frm1601EQ:txtAtcCd1": "WI010", "frm1601EQ:txtTaxBase1": "250.5"}),
        );
        assert_eq!(
            fill("1601EQ", &eq["draft"], json!({"frm1601EQ:txtAtcCd1": ""}))["removes"]["message"],
            "Clearing this ATC removes its row and its tax base of ₱250.50. Continue?"
        );
        // 1601EQ items 4 and 11 go through the form's own setters: the rows
        // go, and the host asks first.
        let no = fill(
            "1601EQ",
            &eq["draft"],
            json!({"frm1601EQ:optWithheld:N": "true", "frm1601EQ:optWithheld:Y": "false"}),
        );
        assert_eq!(no["draft"]["schedule"], json!([]));
        assert_eq!(
            no["removes"]["message"],
            "Changing item 4 to No removes the 1 Part II ATC row you typed. Continue?"
        );
        let government = fill(
            "1601EQ",
            &eq["draft"],
            json!({"frm1601EQ:optCategory:G": "true", "frm1601EQ:optCategory:P": "false"}),
        );
        assert_eq!(government["draft"]["schedule"], json!([]));
        assert_eq!(government["draft"]["category"], "government");
        assert_eq!(
            government["removes"]["message"],
            "Changing item 11 removes the 1 Part II ATC row you typed. Continue?"
        );
        // A cleared ATC in the same batch as an answer that closes the
        // section: the answer's question.
        let batch = fill(
            "1601FQ",
            &based["draft"],
            json!({"frm1601FQ:txtAtcCode1": "", "frm1601FQ:TaxWithheld_2": "true", "frm1601FQ:TaxWithheld_1": "false"}),
        );
        assert_eq!(
            batch["removes"]["message"],
            "You are about to change the value to 'No'. Doing this will clear the entries in Part II and Schedule II."
        );
    }

    #[test]
    fn fq_item_4_no_asks_the_official_sentence_and_leaves_schedule_1() {
        setup();
        let answered = fill(
            "1601FQ",
            &open("1601FQ", 3)["draft"],
            json!({"frm1601FQ:TaxWithheld_1": "true", "frm1601FQ:CatAgent_P": "true", "frm1601FQ:SpecialTax_1": "true"}),
        );
        let chosen = fill(
            "1601FQ",
            &answered["draft"],
            json!({"frm1601FQ:txtAtcCode1": "catalog:0", "frm1601FQ:txtTaxBase1": "1000", "txtAmtIncomePay0": "42", "txtRate0": "10"}),
        );
        assert_eq!(chosen["rejected"], json!({}), "{chosen}");
        let saved = save("1601FQ", &chosen["draft"]);
        let id = stored_id(&saved);

        // An imported/unanswered draft can hold rows its current answers did
        // not type. Exercise that shape directly in the stored bytes.
        let mut imported: Value = serde_json::from_str(&raw_row(id).1).unwrap();
        imported["any_tax_withheld"] = Value::Null;
        raw_exec(
            "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
            &[&serde_json::to_string(&imported).unwrap(), &id.to_string()],
        );
        let folder = tempfile::tempdir().unwrap();
        let archive = folder.path().join("profile.zip");
        with_database(|db| {
            bir_core::export::export_profile_data(db, TIN, &archive, None)
                .map_err(|error| host_error(error.to_string()))
        })
        .unwrap();
        setup();
        with_database(|db| {
            bir_core::import::import_profile_data(db, &archive)
                .map_err(|error| host_error(error.to_string()))
        })
        .unwrap();
        let opened = open("1601FQ", 3);
        assert_eq!(opened["draft"]["any_tax_withheld"], Value::Null);
        assert_eq!(opened["draft"]["schedule"].as_array().unwrap().len(), 1);

        let closed = fill(
            "1601FQ",
            &opened["draft"],
            json!({"frm1601FQ:TaxWithheld_2": "true", "frm1601FQ:TaxWithheld_1": "false"}),
        );
        assert_eq!(
            closed["removes"]["message"],
            "You are about to change the value to 'No'. Doing this will clear the entries in Part II and Schedule II."
        );
        assert_eq!(closed["draft"]["schedule"], json!([]), "ATCs untick");
        assert_eq!(
            closed["draft"]["schedule1"][0]["income_payment"], 42.0,
            "Schedule 1 is untouched"
        );
        save("1601FQ", &closed["draft"]);
        assert_eq!(
            open("1601FQ", 3)["notes"],
            json!([]),
            "the ask-first prompt is the one announcement"
        );
    }

    fn grid_form() -> Value {
        json!({"c": "TEST", "parts": [{"n": "Part I", "items": [
            {"no": "1", "l": "One", "p": 1, "f": [{"k": "a", "t": "text", "l": "A"}]}
        ]}]})
    }

    /// PR 2 review: a layout grid naming a box the form does not have is a
    /// hard error naming the form and the entry, never a silently missing
    /// table.
    #[test]
    #[should_panic(expected = "TEST: schema-overrides.json layout grid \"Rows\": names `missing`")]
    fn a_layout_grid_naming_a_missing_box_fails_loudly() {
        let layout = json!({"parts": [{"n": "P", "items": [
            {"no": "", "l": "Rows", "grid": {"cols": ["A"], "keys": [["a"], ["missing"]]}}
        ]}]});
        apply_layout(&mut grid_form(), &layout);
    }

    /// PR 2 review: a layout grid with an empty first row fails loudly too.
    #[test]
    #[should_panic(expected = "TEST: schema-overrides.json layout grid \"Rows\": has an empty row")]
    fn a_layout_grid_with_an_empty_row_fails_loudly() {
        let layout = json!({"parts": [{"n": "P", "items": [
            {"no": "", "l": "Rows", "grid": {"cols": [], "keys": [[]]}}
        ]}]});
        apply_layout(&mut grid_form(), &layout);
    }

    /// PR 2 review: 1603Q Schedule I's ATC, divisor and rate are the
    /// sheet's preprinted values (writer-cells not_joined): shown as they
    /// print, and their note says so, never "can't be filled yet".
    #[test]
    fn form_1603q_preprinted_schedule_cells_say_so() {
        setup();
        let opened = open("1603Q", 3);
        for (key, value) in [
            ("frm1603Q:Sched1:txtATC1", "WF360"),
            ("frm1603Q:Sched1:txtDivisor2", "75%"),
            ("frm1603Q:Sched1:txtTaxRate1", "35%"),
            ("frm1603Q:Sched1:txtTaxRate2", "25%"),
        ] {
            assert_eq!(opened["values"][key], value, "{key}");
            assert_eq!(
                opened["lock_notes"][key],
                rows_withholding::PREPRINTED,
                "{key}"
            );
        }
        let cells = q3_writer_cells("1603q-2018");
        let preprinted = cells["not_joined"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|j| j["reason"].as_str().unwrap().contains("preprinted"))
            .flat_map(|j| j["writer_keys"].as_array().unwrap().clone())
            .count();
        assert_eq!(preprinted, 6);
    }

    /// Item 3: boxes the official page leaves open but the models never
    /// stored now save: 1801/2200A/2200T Details of Payment, 2200C's number
    /// of sheets attached and 1701MS's signatory name and representative.
    #[test]
    fn open_boxes_the_models_now_keep_save() {
        setup();
        for (code, period, edits, check) in [
            (
                "2200A",
                7,
                json!({
                    "frm2200Av2020:cashBank": "BDO",
                    "frm2200Av2020:cashAmt": "1,000.00",
                    "frm2200Av2020:taxNum": "TDM-9",
                }),
                ("frm2200Av2020:taxNum", "TDM-9"),
            ),
            (
                "2200T",
                7,
                json!({"frm2200Tv2020:checkNum": "CHK-1"}),
                ("frm2200Tv2020:checkNum", "CHK-1"),
            ),
            (
                "1801",
                1,
                json!({"frm1801v2018taxkNum": "TDM-2"}),
                ("frm1801v2018taxkNum", "TDM-2"),
            ),
            (
                "2200C",
                7,
                json!({"frm2200C:txtPg1I4NoSheets": "2"}),
                ("frm2200C:txtPg1I4NoSheets", "2"),
            ),
            (
                "1701MS",
                0,
                json!({"frm1701MS:printedName": "Juan Dela Cruz"}),
                ("frm1701MS:printedName", "Juan Dela Cruz"),
            ),
        ] {
            let opened = open(code, period);
            assert!(opened["locks"].get(check.0).is_none(), "{code} {}", check.0);
            let filled = fill(code, &opened["draft"], edits);
            assert_eq!(filled["rejected"], json!({}), "{code}");
            save(code, &filled["draft"]);
            let reopened = open(code, period);
            assert_eq!(reopened["values"][check.0], check.1, "{code} {}", check.0);
        }
    }

    /// N04: 1707A rows 4 and after save. Schedules 1 and 2 print rows 1-4;
    /// the official "More" pop-up holds row 4 onward, and its row k is draft
    /// row 3+k. Once a schedule has more than four rows, printed row 4 reads
    /// OTHERS with the continuation totals.
    #[test]
    fn rows_1707a_continuation_tables_save() {
        setup();
        let form = schema_entry("1707A").unwrap();
        // Both schedules' tables sit in "Part IV · Schedules", as the sheet
        // prints them, since PR 8's printed layout.
        let table = |first: &str| -> Value {
            form["parts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|part| part["n"] == "Part IV · Schedules")
                .expect("1707A has Part IV")["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|it| it["keys"][0][0] == first)
                .unwrap_or_else(|| panic!("table starting {first}"))
                .clone()
        };
        let s1 = table("frm1707Av2021:txtS1C1DateOfTransaction_1");
        assert_eq!(
            (s1["rows"].clone(), s1["start"].clone()),
            (json!(11), json!(4))
        );
        assert_eq!(s1["keys"][10][5], "frm1707Av2021:txtS1C6TaxPaid_11");
        assert!(s1["cols"][4].get("c").is_some() && s1["cols"][3].get("c").is_none());
        let s2 = table("frm1707Av2021:txtS2C1DateOfTransaction_1");
        assert_eq!(s2["rows"], 9);
        assert!(s2["cols"][4].get("c").is_some());
        let printed = table("frm1707Av2021:txtS1C1DateOfTransactionI1");
        assert_eq!(printed["cols"][0]["l"], "Sch. 1 (A) Date of Transaction");

        let opened = open("1707A", 1);
        let mut edits = serde_json::Map::new();
        for (n, key) in ["I1", "I2", "I3", "_1", "_2"].iter().enumerate() {
            let put = |edits: &mut serde_json::Map<String, Value>, col: &str, value: Value| {
                edits.insert(format!("frm1707Av2021:txtS1{col}{key}"), value);
            };
            put(&mut edits, "C1DateOfTransaction", json!("03/15/2026"));
            put(
                &mut edits,
                "C2NameOfCorporateStock",
                json!(format!("Corp {n}")),
            );
            put(&mut edits, "C3SellingPrice", json!("1000"));
            put(&mut edits, "C4Cost", json!("400"));
            put(&mut edits, "C6TaxPaid", json!("10"));
        }
        edits.insert(
            "frm1707Av2021:txtS2C1DateOfTransaction_1".into(),
            json!("03/16/2026"),
        );
        let filled = fill("1707A", &opened["draft"], Value::Object(edits));
        assert_eq!(filled["rejected"], json!({}));
        let gains = filled["draft"]["gains"].as_array().unwrap();
        assert_eq!(gains.len(), 5);
        assert_eq!(gains[4]["corporation"], "Corp 4");
        assert_eq!(filled["draft"]["losses"][3]["date"], "03/16/2026");
        let v = &filled["values"];
        assert_eq!(amount(v, "frm1707Av2021:txtS1C5CapitalGains_2"), 600.0);
        // Printed row 4 is OTHERS with rows 4 and 5 summed.
        assert_eq!(v["frm1707Av2021:txtS1C2NameOfCorporateStockI4"], "OTHERS");
        assert_eq!(amount(v, "frm1707Av2021:txtS1C3SellingPriceI4"), 2000.0);
        assert_eq!(amount(v, "frm1707Av2021:txtS1I20TotalCapitalGains"), 3000.0);

        save("1707A", &filled["draft"]);
        let reopened = open("1707A", 1);
        assert_eq!(reopened["draft"]["gains"], filled["draft"]["gains"]);
        assert_eq!(
            reopened["values"]["frm1707Av2021:txtS1C2NameOfCorporateStock_2"],
            filled["values"]["frm1707Av2021:txtS1C2NameOfCorporateStock_2"]
        );
    }

    /// Item 1: 2550M Schedules 2, 3A, 3B, 6, 7 and 8 save. The page builds
    /// their rows in script; the host writes them into the typed draft, an
    /// amount fills its input tax at 12% before a typed input tax replaces
    /// it, a row cannot skip ahead, clearing a row removes it, Schedule 8
    /// waits for Item 13A, and the rows survive save and reopen.
    #[test]
    fn rows_2550m_schedules_2_to_8_save() {
        setup();
        let form = schema_entry("2550M").unwrap();
        // Each schedule sits in its own part since PR 4's printed layout.
        let table = |first: &str| -> Value {
            form["parts"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|part| part["items"].as_array().unwrap())
                .find(|it| it["keys"][0][0] == first)
                .unwrap_or_else(|| panic!("table starting {first}"))
                .clone()
        };
        let editable = |t: &Value, col: usize| t["cols"][col].get("c").is_none();
        let s2 = table("txtDatePurchased0");
        assert_eq!(s2["rows"], 10);
        assert!((0..4).all(|c| editable(&s2, c)));
        let s3a = table("txtDatePurchased3A0");
        assert!((0..6).all(|c| editable(&s3a, c)));
        assert!(!editable(&s3a, 6) && !editable(&s3a, 7));
        let s3b = table("txtDatePurchased3B0");
        assert_eq!(s3b["keys"][9][3], "txtBalInputTaxPrevious3B9");
        assert!(editable(&s3b, 3) && !editable(&s3b, 7));
        assert!((0..5).all(|c| editable(&table("txtPeriodCovered0"), c)));
        let s7 = table("txtPeriodCoveredSch70");
        assert_eq!(s7["cols"][2]["t"], "text");
        assert!((0..5).all(|c| editable(&table("txtPeriodCoveredSch80"), c)));

        let opened = open("2550M", 8);
        let refused = fill(
            "2550M",
            &opened["draft"],
            json!({"txtNameAgentSch80": "Gov Agency"}),
        );
        assert!(refused["rejected"].get("txtNameAgentSch80").is_some());
        assert_eq!(refused["draft"]["schedule_8"], json!([]));

        let filled = fill(
            "2550M",
            &opened["draft"],
            json!({
                "txtDatePurchased0": "08/05/2026", "txtDescription0": "Office printer",
                "txtAmt0": "85000.55",
                "txtDatePurchased1": "08/20/2026", "txtDescription1": "Delivery bike",
                "txtInputTax1": "14000", "txtAmt1": "120000",
                "txtDatePurchased3A0": "08/10/2026", "txtDescription3A0": "Factory machine",
                "txtAmt3A0": "1500000.25", "txtEstLife3A0": "120", "txtRecogLife3A0": "60",
                "txtDatePurchased3B0": "03/01/2026", "txtDescription3B0": "Warehouse",
                "txtAmt3B0": "2000000", "txtBalInputTaxPrevious3B0": "200000.50",
                "txtEstLife3B0": "120", "txtRecogLife3B0": "50",
                "txtPeriodCovered0": "08/31/2026", "txtNameAgent0": "Sample Agent Corp",
                "txtIncomePayment0": "100000", "txtTotalWithheld0": "5000",
                "txtAppliedCurr0": "4000.50",
                "txtPeriodCovered1": "08/15/2026", "txtNameAgent1": "Agent Two",
                "txtIncomePayment1": "50000", "txtTotalWithheld1": "2500",
                "txtAppliedCurr1": "2500",
                "txtPeriodCoveredSch70": "08/10/2026", "txtNameMillerSch70": "Rice Mill",
                "txtNameTaxPayerSch70": "Sample Dummy", "txtORNumSch70": "OR-12345",
                "txtAmountPaidSch70": "3000", "txtAppliedCurrSch70": "1500.25",
                "frm2550m:txtTax13A": "200000",
                "txtPeriodCoveredSch80": "08/31/2026", "txtNameAgentSch80": "Gov Agency",
                "txtIncomePaymentSch80": "200000", "txtTotalWithheldSch80": "10000",
                "txtAppliedCurrSch80": "10000",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        let d = &filled["draft"];
        assert_eq!(d["schedule_2"][0]["input_tax"], 10_200.07);
        // The typed input tax replaces the 12% (14,400) its amount filled.
        assert_eq!(d["schedule_2"][1]["input_tax"], 14_000.0);
        assert_eq!(d["schedule_totals"]["schedule_2_amount"], 205_000.55);
        assert_eq!(d["schedule_3a"][0]["input_tax"], 180_000.03);
        assert_eq!(d["schedule_3a"][0]["allowable_input_tax"], 3_000.0);
        assert_eq!(d["schedule_3b"][0]["input_tax"], 200_000.5);
        assert_eq!(d["schedule_3b"][0]["allowable_input_tax"], 4_000.01);
        assert_eq!(d["schedule_totals"]["schedule_6_applied"], 6_500.5);
        assert_eq!(d["schedule_7"][0]["or_number"], "OR-12345");
        assert_eq!(d["schedule_totals"]["schedule_8_withheld"], 10_000.0);
        assert_eq!(amount(&filled["values"], "txtAllowInputTax3A0"), 3_000.0);
        assert_eq!(amount(&filled["values"], "txtmodalTotal23A"), 7_500.0);

        // A row cannot skip ahead; a life outside the page's range is refused.
        let gap = fill("2550M", d, json!({"txtNameAgent3": "Too far"}));
        assert!(gap["rejected"].get("txtNameAgent3").is_some());
        let life = fill("2550M", d, json!({"txtRecogLife3A0": "0"}));
        assert!(life["rejected"].get("txtRecogLife3A0").is_some());
        assert_eq!(life["draft"]["schedule_3a"], d["schedule_3a"]);

        // Clearing every box of Schedule 6 row 1 removes it; row 2 moves up.
        let cleared = fill(
            "2550M",
            d,
            json!({
                "txtPeriodCovered0": "", "txtNameAgent0": "", "txtIncomePayment0": "",
                "txtTotalWithheld0": "", "txtAppliedCurr0": "",
            }),
        );
        assert_eq!(cleared["rejected"], json!({}));
        assert_eq!(cleared["draft"]["schedule_6"].as_array().unwrap().len(), 1);
        assert_eq!(cleared["values"]["txtNameAgent0"], "AGENT TWO");
        assert_eq!(cleared["values"].get("txtNameAgent1"), None);

        save("2550M", d);
        let reopened = open("2550M", 8);
        assert_eq!(reopened["draft"]["schedule_2"], d["schedule_2"]);
        assert_eq!(reopened["draft"]["schedule_8"], d["schedule_8"]);
        assert_eq!(reopened["values"]["txtDescription3A0"], "FACTORY MACHINE");
        assert_eq!(amount(&reopened["values"], "txtAmountPaidSch70"), 3_000.0);
        let map = with_database(|db| print_map(db, kind_of("2550M")?, &reopened["draft"])).unwrap();
        assert_eq!(
            map.0.get("txtNameMillerSch70").map(String::as_str),
            Some("RICE MILL")
        );

        // A row problem lands on that row's boxes.
        let blank = fill("2550M", d, json!({"txtDescription1": ""}));
        let validated = call_async(
            "screen_form_validate",
            vec!["2550M".into(), json(blank["draft"].clone())],
        )
        .unwrap();
        let row = validated["errors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["field"] == "schedule_2[1]")
            .expect("Schedule 2 row 2 error");
        assert!(
            row["keys"]
                .as_array()
                .unwrap()
                .contains(&json!("txtDescription1"))
        );
        assert_error_keys_on_screen("2550M", &validated["errors"]);
    }

    /// Table cells whose dropdown list a catalog supplies: 1601FQ's 41 Part
    /// II ATC rows and Schedule 1's ten lists, 2550M's 36 Schedule 1 ATCs,
    /// 1601EQ's 30 Part II ATC rows, 1801's seven, 1600WP's two, 2551Q's
    /// six Schedule 1 ATCs (PR 1), 1600PT's 31 and 1600VT's 13 Part II ATC
    /// rows (PR 3), and 2000's three Schedule 1 ATCs and 2553's five row
    /// ATCs, items 14B to 18B (PR 4).
    const CATALOG_TABLE_CELLS: usize = 51 + 36 + 30 + 7 + 2 + 6 + 31 + 13 + 3 + 5;

    #[test]
    fn catalog_lists_have_unique_values_across_the_schema() {
        let mut supplied = 0;
        let mut cells = 0;
        let mut missing = Vec::new();
        for form in schema() {
            let code = form["c"].as_str().unwrap();
            let options = catalogs::options(kind_of(code).unwrap(), &Value::Null);
            for (key, rows) in options.as_object().unwrap() {
                let rows = rows.as_array().unwrap();
                let unique: BTreeSet<_> =
                    rows.iter().map(|o| o["value"].as_str().unwrap()).collect();
                assert_eq!(
                    unique.len(),
                    rows.len(),
                    "{code} {key} repeats a dropdown value"
                );
                assert!(
                    rows.iter()
                        .all(|o| o["label"].as_str().is_some_and(|s| !s.is_empty())),
                    "{code} {key}"
                );
            }
            for part in form["parts"].as_array().unwrap() {
                for item in part["items"].as_array().unwrap() {
                    for f in item["f"].as_array().into_iter().flatten() {
                        if f["t"] == "sel" && f["o"].as_array().is_none_or(Vec::is_empty) {
                            let key = f["k"].as_str().unwrap();
                            if options.get(key).is_some() {
                                supplied += 1;
                            } else {
                                missing.push(format!("{code} {key}"));
                            }
                        }
                    }
                    // A table's dropdown column: every cell has its list.
                    let cols = item["cols"].as_array();
                    for row in item["keys"].as_array().into_iter().flatten() {
                        for (c, key) in row.as_array().into_iter().flatten().enumerate() {
                            let col = &cols.unwrap()[c];
                            if col["t"] == "sel" && col["o"].as_array().is_none_or(Vec::is_empty) {
                                let key = key.as_str().unwrap();
                                if options.get(key).is_some() {
                                    cells += 1;
                                } else {
                                    missing.push(format!("{code} {key} (table cell)"));
                                }
                            }
                        }
                    }
                }
            }
        }
        println!(
            "Catalogs supply {supplied} schema dropdowns (including dependent lists awaiting a parent) and {cells} table cells; remaining: {missing:#?}"
        );
        // Explicitly retain the non-catalog / unbound cases as open work.
        // They must not silently turn into an incomplete catalog rollout.
        // D01-D10 left this list with reviewed schema
        // options (schema-overrides.json, from each form's official HTA).
        // 80, plus 1606 Item 16A and 1706 Item 14A's RDO lists (R05), less
        // 2551Q's six Schedule 1 ATC lists (PR 1) and 1601FQ Schedule 1's
        // ten Treaty Code and ATC lists (PR 2), table cells now, and less
        // 1600PT's and 1600VT's mirrored item 6 RDO list (rdoPg1Pt1I6RDO),
        // hidden since PR 3, less 2000's three Schedule 1 ATC lists, table
        // cells now, and plus 2000's Item 5 RDO list (PR 4), and plus 3 for
        // 1604C, 1604E and 1604F (PR 6, item 5 RDO), and plus 4 for 1702RT,
        // 1702MX, 1702EX and 1707A (PR 8, each one's item 7 RDO list, now
        // drawn), and plus 4 for 1701 and 1701A (PR 7: their RDO lists,
        // item 5 and the spouse's, 1701 Part IV item 2 and 1701A item 67,
        // drawn now), less 1 for 2552 (PR 9: its item 5 runtime RDO select is
        // a hidden copy of the printed item 5 box) and plus 1 for 1707 (PR 9:
        // its item 5 RDO list, now a box of its printed item), less 3 for
        // 2200C, 2200M and 2200P (PR 11: their second RDO select,
        // rdoPg1Pt1I6RDO, repeats the item's RDO box and is not drawn), and
        // plus 2 for 0605's Items 6 and 8 (form-fields PR 1, B2: the ATC and
        // tax type picks from the official lists):
        // 82 - 6 - 10 - 2 - 3 + 1 + 3 + 4 + 4 - 1 + 1 - 3 + 2.
        // Table cells are counted apart: the 36 2550M Schedule 1 ATC lists
        // (N03), 1601EQ's 30 and 1601FQ's 41 Part II ATC rows, 1601FQ
        // Schedule 1's ten lists, 2551Q's six, and the other forms' tables.
        assert_eq!(supplied, 72);
        assert_eq!(cells, CATALOG_TABLE_CELLS);
        let atc = catalogs::options(AgentFormKind::Form2551Q, &Value::Null);
        for row in 1..=6 {
            assert!(
                atc[format!("drpATC{row}")]
                    .as_array()
                    .is_some_and(|list| !list.is_empty()),
                "2551Q drpATC{row} keeps its catalog list in the table"
            );
        }
        assert!(missing.is_empty(), "dropdowns without choices: {missing:?}");
    }

    #[test]
    fn screen_form_schema_returns_one_forms_entry() {
        use_ephemeral_database();
        let entry = call("screen_form_schema", vec!["1601-C".into()]).expect("1601C schema");
        assert_eq!(entry["c"], "1601C");
        assert!(
            entry["parts"]
                .as_array()
                .is_some_and(|parts| !parts.is_empty())
        );
        assert!(schema_keys("1601C").contains("frm1601c:txtMonth"));
        assert!(call("screen_form_schema", vec!["9999".into()]).is_err());
    }

    #[test]
    fn screen_forms_index_lists_all_43_forms() {
        use_ephemeral_database();
        let index = call("screen_forms_index", vec![]).expect("index");
        let rows = index.as_array().expect("array");
        assert_eq!(rows.len(), 43);
        for row in rows {
            for field in ["c", "t", "rev", "freq", "pages", "n", "q"] {
                assert!(
                    row.get(field).is_some_and(|value| !value.is_null()),
                    "{row} lacks {field}"
                );
            }
            let code = row["c"].as_str().unwrap();
            assert!(
                AgentFormKind::from_code(code).is_some(),
                "{code} is an agent form"
            );
        }
        assert!(rows.iter().any(|row| row["c"] == "0619E"));
    }

    /// The Form library's list is served without building a form: what it
    /// lists of each form is what the built form holds.
    #[test]
    fn the_forms_index_is_what_every_built_form_holds() {
        let forms = parse_form_schemas();
        let mut codes = BTreeSet::new();
        for form in &forms {
            assert!(
                codes.insert(form.code.clone()),
                "{:?} is in forms-schema.json twice",
                form.code
            );
            let built = form.built();
            for key in ["c", "t", "rev", "freq", "pages", "n", "q"] {
                assert_eq!(form.index[key], built[key], "{:?}: {key}", form.code);
            }
        }
    }

    /// B13 (pick Q13): on the built page schema — what the page draws after
    /// `withoutHidden` — a line-of-business row holds only line-of-business
    /// boxes, a name row is never titled for the line of business, no
    /// developer caption reaches a drawn row, box or column, a line-of-
    /// business box sits only under a line-of-business title, and the
    /// date-of-birth and email rows hold their own boxes. It names every
    /// broken row at once.
    #[test]
    fn every_drawn_row_keeps_its_printed_title() {
        /// The fields a row draws: the page's `withoutHidden` drops the rest.
        fn drawn_fields(item: &Value) -> Vec<&Value> {
            item["f"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|field| field["t"].as_str() != Some("hidden"))
                .collect()
        }
        /// Whether the page draws the item: a table with a drawn column, a
        /// drawn field, or a printed note that takes no box.
        fn drawn(item: &Value) -> bool {
            if item.get("rows").is_some() {
                return item["cols"]
                    .as_array()
                    .is_some_and(|cols| cols.iter().any(|c| c["t"].as_str() != Some("hidden")));
            }
            !drawn_fields(item).is_empty() || item.get("note").is_some()
        }
        /// A developer caption the overrides were meant to retire
        /// (/Current UI page|ATC (selector|catalog) slot|Item Schedule \d|^Container$/i).
        fn dev_caption(label: &str) -> bool {
            let label = label.trim().to_lowercase();
            if label == "container"
                || label.contains("current ui page")
                || label.contains("atc selector slot")
                || label.contains("atc catalog slot")
            {
                return true;
            }
            label.match_indices("item schedule ").any(|(at, _)| {
                label[at + "item schedule ".len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_digit())
            })
        }
        /// A box's caption words as a reader sees them: its label and its key's tail.
        fn words(field: &Value) -> (String, String) {
            let label = field["l"].as_str().unwrap_or_default().to_lowercase();
            let key = field["k"].as_str().unwrap_or_default();
            let tail = key.rsplit(':').next().unwrap_or(key).to_lowercase();
            (label, tail)
        }
        /// A line-of-business box (txtLOB, txtLineBus, "Line of business (profile)").
        fn lob_field(field: &Value) -> bool {
            let (label, tail) = words(field);
            label.contains("line of business")
                || label.contains("line bus")
                || tail.contains("lineofbusiness")
                || tail.contains("linebus")
                || tail.contains("txtlob")
                || tail.starts_with("lob")
        }
        /// A withholding-agent/taxpayer name box.
        fn name_field(field: &Value) -> bool {
            let (label, tail) = words(field);
            (label.contains("name")
                && [
                    "withholding agent",
                    "taxpayer",
                    "seller",
                    "buyer",
                    "spouse",
                    "registered",
                ]
                .iter()
                .any(|who| label.contains(who)))
                || tail.contains("taxpayername")
                || tail.contains("withholdingagentsname")
                || tail.contains("registeredname")
                || tail.contains("sellername")
                || tail.contains("buyername")
                || tail.contains("spousename")
        }
        /// A date box: a whole-date control or a month/day/year part.
        fn date_field(field: &Value) -> bool {
            if field["t"].as_str() == Some("date") {
                return true;
            }
            let (label, tail) = words(field);
            label.contains("birth")
                || label.contains("date of birth")
                || tail.contains("birth")
                || label
                    .split(|c: char| !c.is_alphabetic())
                    .any(|w| matches!(w, "month" | "day" | "year"))
                || tail.contains("month")
                || tail.contains("day")
                || tail.contains("year")
        }
        /// An email box.
        fn email_field(field: &Value) -> bool {
            let (label, tail) = words(field);
            field["t"].as_str() == Some("email")
                || label.contains("email")
                || label.contains("e-mail")
                || tail.contains("email")
        }
        /// An address box (an "Email Address" caption is not one).
        fn address_field(field: &Value) -> bool {
            let (label, tail) = words(field);
            tail.contains("address")
                || tail.contains("addr")
                || (label.contains("address")
                    && !label.starts_with("email")
                    && !label.starts_with("e-mail"))
        }
        /// Collects every broken row, so one run names them all.
        macro_rules! flag {
            ($bad:ident, $ok:expr, $($why:tt)+) => {
                if !$ok {
                    $bad.push(format!($($why)+));
                }
            };
        }
        let mut bad: Vec<String> = Vec::new();
        let forms = parse_form_schemas();
        assert_eq!(forms.len(), 43);
        for form in &forms {
            let code = form.code.as_deref().unwrap_or("?");
            for (pi, part) in form.built()["parts"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
            {
                for (ii, item) in part["items"].as_array().into_iter().flatten().enumerate() {
                    if !drawn(item) {
                        continue;
                    }
                    let title = item["l"].as_str().unwrap_or_default();
                    let title_l = title.to_lowercase();
                    let at = format!("{code} part {pi} item {ii} \"{title}\"");
                    flag!(bad, !dev_caption(title), "{at}: developer caption on a row");
                    let fields = drawn_fields(item);
                    for field in &fields {
                        flag!(
                            bad,
                            !dev_caption(field["l"].as_str().unwrap_or_default()),
                            "{at}: developer caption on box {}",
                            field["k"].as_str().unwrap_or_default()
                        );
                    }
                    // A drawn table's columns are its box captions.
                    if item.get("rows").is_some() {
                        for col in item["cols"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|c| c["t"].as_str() != Some("hidden"))
                        {
                            flag!(
                                bad,
                                !dev_caption(col["l"].as_str().unwrap_or_default()),
                                "{at}: developer caption on a column"
                            );
                        }
                    }
                    // (1) A line-of-business row holds only line-of-business boxes.
                    if title_l.contains("line of business") {
                        for field in &fields {
                            flag!(
                                bad,
                                lob_field(field),
                                "{at} holds {} \"{}\"",
                                field["k"].as_str().unwrap_or_default(),
                                field["l"].as_str().unwrap_or_default()
                            );
                        }
                    }
                    // A line-of-business box sits only under a line-of-business
                    // title (tables' cells are schedule values, not rows).
                    if item.get("rows").is_none() {
                        for field in &fields {
                            if lob_field(field) {
                                flag!(
                                    bad,
                                    title_l.contains("line of business"),
                                    "{at} holds line-of-business box {} \"{}\"",
                                    field["k"].as_str().unwrap_or_default(),
                                    field["l"].as_str().unwrap_or_default()
                                );
                            }
                        }
                    }
                    // (2) A row holding a name box is not titled for the line of business.
                    if fields.iter().any(|field| name_field(field)) {
                        flag!(
                            bad,
                            !title_l.contains("line of business"),
                            "{at} is a name row titled for the line of business"
                        );
                    }
                    // (4) A "Date of Birth" row holds a date box and no address
                    // box; an "Email" row holds no date box.
                    let dob = title_l.contains("date of birth")
                        || title_l
                            .split(|c: char| !c.is_alphabetic())
                            .any(|w| w == "dob");
                    if dob {
                        flag!(
                            bad,
                            fields.iter().any(|field| date_field(field)),
                            "{at} holds no date box"
                        );
                        for field in &fields {
                            flag!(
                                bad,
                                !address_field(field),
                                "{at} holds address box {} \"{}\"",
                                field["k"].as_str().unwrap_or_default(),
                                field["l"].as_str().unwrap_or_default()
                            );
                        }
                    }
                    if title_l.contains("email") || title_l.contains("e-mail") {
                        for field in &fields {
                            flag!(
                                bad,
                                !date_field(field),
                                "{at} holds date box {} \"{}\"",
                                field["k"].as_str().unwrap_or_default(),
                                field["l"].as_str().unwrap_or_default()
                            );
                        }
                    }
                    // A row titled for the email address alone holds only email boxes.
                    if title_l.starts_with("email") || title_l.starts_with("e-mail") {
                        for field in &fields {
                            flag!(
                                bad,
                                email_field(field),
                                "{at} holds {} \"{}\"",
                                field["k"].as_str().unwrap_or_default(),
                                field["l"].as_str().unwrap_or_default()
                            );
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{} rows:\n{}", bad.len(), bad.join("\n"));
    }

    /// Opening one form builds that form and no other.
    #[test]
    fn a_form_is_built_on_its_first_use_and_alone() {
        let forms = parse_form_schemas();
        assert!(forms.iter().all(|form| form.built.get().is_none()));
        let wanted = forms
            .iter()
            .find(|form| form.code.as_deref() == Some("2551Q"))
            .expect("2551Q");
        assert!(!wanted.keys().is_empty());
        let built = forms.iter().filter(|form| form.built.get().is_some());
        assert_eq!(built.count(), 1);
    }

    /// A correction reaches every field of its key, the column of a table
    /// that holds the key as a cell, and a control an earlier `add:`
    /// correction appended.
    #[test]
    fn a_correction_finds_its_key_in_fields_columns_and_added_controls() {
        let mut form = json!({"c": "X", "parts": [
            {"items": [
                {"f": [{"k": "a", "l": "A", "t": "text"}, {"k": "b", "l": "B", "t": "text"}]},
                {
                    "rows": 2,
                    "cols": [{"l": "One", "t": "text"}, {"l": "Two", "t": "text"}],
                    "keys": [["c1", "c2"], ["c3", "c4"]],
                },
            ]},
            {"items": [{"f": [{"k": "a", "l": "A again", "t": "text"}]}]},
        ]});
        let fixes = json!({
            "a": {"label": "Fixed"},
            "c4": {"kind": "money"},
            "add:0:0": {"fields": [{"k": "n", "l": "New", "t": "text"}]},
            "n": {"kind": "int"},
        });
        apply_overrides(&mut form, fixes.as_object().unwrap());
        let first = &form["parts"][0]["items"];
        assert_eq!(first[0]["f"][0]["l"], "Fixed");
        assert_eq!(
            form["parts"][1]["items"][0]["f"][0]["l"], "Fixed",
            "every field of the key"
        );
        assert_eq!(first[0]["f"][1]["l"], "B");
        assert_eq!(
            first[1]["cols"][1]["t"], "money",
            "a cell's correction is its column's"
        );
        assert_eq!(first[1]["cols"][0]["t"], "text");
        assert_eq!(
            first[0]["f"][2]["t"], "int",
            "a control an earlier correction added"
        );
    }

    #[test]
    fn screen_form_open_names_the_boxes_the_profile_fills() {
        setup();
        let open = |code: &str, period: i64| {
            let future = module()
                .begin(
                    "screen_form_open",
                    &args(vec![TIN.into(), code.into(), YEAR.into(), period.into()]),
                )
                .expect("sync half");
            to_json(&block_on(future).expect("future"))
        };
        let has = |opened: &Value, key: &str| {
            opened["profile"]
                .as_array()
                .is_some_and(|keys| keys.iter().any(|k| k == key))
        };
        let q = open("1603Q", 1);
        assert!(has(&q, "frm1603Q:rdoCode"), "{}", q["profile"]);
        // The treaty choice is the filer's (D01), whatever the schema guessed.
        assert!(!has(&q, "frm1603Q:selTreaty"));
        let pt = open("1600PT", 3);
        assert!(!has(&pt, "frm1600PT:Pg2Sc1TIN1"), "a payee TIN is typed");
    }

    #[test]
    fn taxpayer_name_boxes_come_from_the_profile() {
        setup();
        for (code, key) in [
            ("1700", "frm1700:txtPg1I7TaxpayerName"),
            ("1700", "frm1700:txtPg2TaxpayerName"),
            ("1701A", "frm1701A:txtTaxpayerName"),
            ("1702Q", "frm1702q:txtTaxpayerName1"),
        ] {
            let opened = open(code, if code == "1702Q" { 1 } else { 0 });
            assert!(opened["locks"].get(key).is_some(), "{key} is read-only");
            assert!(
                opened["profile"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|k| k == key),
                "{key} is marked as from the profile"
            );
        }
        // The spouse's name is typed by the filer.
        let opened = open("1700", 0);
        assert!(opened["locks"].get("frm1700:txtPg1I21SpouseName").is_none());
    }

    #[test]
    fn form_1701_item6_keeps_one_filer_type_and_maps_each_box() {
        setup();
        let opened = open("1701", 0);
        let k = |c: &str| format!("frm1701:rdoPg1I6TaxpayerType{c}");
        let ticked = |f: &Value| -> Vec<&str> {
            ["S", "P", "E", "T", "C"]
                .into_iter()
                .filter(|c| f["values"][k(c)] == "true")
                .collect()
        };
        let item6_error = |f: &Value| {
            let v = call_async(
                "screen_form_validate",
                vec!["1701".into(), json(f["draft"].clone())],
            )
            .unwrap();
            v["errors"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["message"].as_str().is_some_and(|m| m.contains("Item 6.")))
        };
        // Compensation Earner alone is selectable and is a filer type.
        let c = fill("1701", &opened["draft"], json!({ k("C"): "true" }));
        assert_eq!(ticked(&c), ["C"]);
        assert!(!item6_error(&c), "C alone answers Item 6");
        // Each business type ticks its own box only; a pill-style batch too.
        for pick in ["S", "P", "E", "T"] {
            let mut batch = Map::new();
            for other in ["S", "P", "E", "T"] {
                batch.insert(
                    k(other),
                    json!(if other == pick { "true" } else { "false" }),
                );
            }
            let f = fill("1701", &opened["draft"], Value::Object(batch));
            assert_eq!(ticked(&f), [pick], "batch picking {pick}");
            assert!(!item6_error(&f));
            let single = fill("1701", &opened["draft"], json!({ k(pick): "true" }));
            assert_eq!(ticked(&single), [pick], "single tick {pick}");
        }
        // Switching keeps one; unticking clears instead of jumping.
        let s = fill("1701", &opened["draft"], json!({ k("S"): "true" }));
        let p = fill("1701", &s["draft"], json!({ k("P"): "true" }));
        assert_eq!(ticked(&p), ["P"]);
        let none = fill("1701", &p["draft"], json!({ k("P"): "false" }));
        assert_eq!(ticked(&none), Vec::<&str>::new(), "untick clears Item 6");
        let noop = fill("1701", &p["draft"], json!({ k("S"): "false" }));
        assert_eq!(ticked(&noop), ["P"], "unticking an unticked box is a no-op");
        // Mixed income: C beside S or P, in either order.
        let mixed = fill("1701", &p["draft"], json!({ k("C"): "true" }));
        assert_eq!(ticked(&mixed), ["P", "C"]);
        let mixed2 = fill("1701", &c["draft"], json!({ k("S"): "true" }));
        assert_eq!(ticked(&mixed2), ["S", "C"]);
        let back = fill("1701", &mixed2["draft"], json!({ k("S"): "false" }));
        assert_eq!(ticked(&back), ["C"]);
        let estate = fill("1701", &mixed["draft"], json!({ k("E"): "true" }));
        assert_eq!(ticked(&estate), ["E"], "Estate is not mixed income");
        // A three-way radio elsewhere (1700 civil status) also stays single.
        let o = open("1700", 0);
        let cs = |c: &str| format!("frm1700:rdoPg1I15CivilStatus{c}");
        let mut batch = Map::new();
        for c in ["S", "M", "LS", "W"] {
            batch.insert(cs(c), json!(if c == "W" { "true" } else { "false" }));
        }
        let f = fill("1700", &o["draft"], Value::Object(batch));
        let on: Vec<_> = ["S", "M", "LS", "W"]
            .into_iter()
            .filter(|c| f["values"][cs(c)] == "true")
            .collect();
        assert_eq!(on, ["W"]);
    }

    /// The page's row, the draft and the live preview's printed boxes agree
    /// after every Item 6 click, whether the preview gets the edit staged
    /// (before the flush) or the flushed draft.
    #[test]
    fn form_1701_item6_page_draft_and_preview_agree() {
        setup();
        let kind = kind_of("1701").unwrap();
        let opened = open("1701", 0);
        let k = |c: &str| format!("frm1701:rdoPg1I6TaxpayerType{c}");
        let codes = ["S", "P", "E", "T", "C"];
        let printed = |draft: &Value| -> Vec<&str> {
            let map = with_database(|db| print_map(db, kind, draft)).unwrap().0;
            codes
                .into_iter()
                .filter(|c| {
                    let tail = format!("rdoPg1I6TaxpayerType{c}");
                    map.iter().any(|(key, v)| {
                        key.rsplit(':').next() == Some(tail.as_str()) && v == "true"
                    })
                })
                .collect()
        };
        let steps: Vec<(&str, &str, Vec<&str>)> = vec![
            ("S", "true", vec!["S"]),
            ("P", "true", vec!["P"]),
            ("E", "true", vec!["E"]),
            ("T", "true", vec!["T"]),
            ("C", "true", vec!["C"]),
            ("C", "false", vec![]),
            ("P", "true", vec!["P"]),
            ("P", "false", vec![]),
            ("S", "true", vec!["S"]),
            ("P", "true", vec!["P"]),
            ("C", "true", vec!["P", "C"]),
            ("P", "false", vec!["C"]),
            ("C", "false", vec![]),
        ];
        let mut draft = opened["draft"].clone();
        for (code, value, want) in steps {
            let edit = json!({ k(code): value });
            // Preview with the edit staged, as the live sync sends it.
            let mut staged = draft.clone();
            apply_screen_edits(
                kind,
                &mut staged,
                edit.as_object().unwrap(),
                true,
                &BTreeSet::new(),
            )
            .unwrap();
            agent::compute(kind, &mut staged).unwrap();
            let filled = fill("1701", &draft, edit);
            let page: Vec<&str> = codes
                .into_iter()
                .filter(|c| filled["values"][k(c)] == "true")
                .collect();
            assert_eq!(page, want, "page after {code}={value}");
            assert_eq!(
                printed(&staged),
                want,
                "staged preview after {code}={value}"
            );
            assert_eq!(
                printed(&filled["draft"]),
                want,
                "preview of the flushed draft after {code}={value}"
            );
            draft = filled["draft"].clone();
        }
        // Item 7: each ATC ticks its own box on the page and the print, one
        // at a time; unticking the ticked one clears it.
        let atcs = [
            "II012", "II014", "II013", "II011", "II015", "II017", "II016",
        ];
        let a = |c: &str| format!("frm1701:rdoPg1I7ATC_{c}");
        let atc_printed = |draft: &Value| -> Vec<&str> {
            let map = with_database(|db| print_map(db, kind, draft)).unwrap().0;
            atcs.into_iter()
                .filter(|c| map.get(&a(c)).is_some_and(|v| v == "true"))
                .collect()
        };
        let mut draft = opened["draft"].clone();
        for code in atcs {
            let mut batch = Map::new();
            for other in atcs {
                batch.insert(
                    a(other),
                    json!(if other == code { "true" } else { "false" }),
                );
            }
            let filled = fill("1701", &draft, Value::Object(batch));
            let page: Vec<&str> = atcs
                .into_iter()
                .filter(|c| filled["values"][a(c)] == "true")
                .collect();
            assert_eq!(page, [code], "page ATC {code}");
            assert_eq!(atc_printed(&filled["draft"]), [code], "print ATC {code}");
            draft = filled["draft"].clone();
        }
        let cleared = fill("1701", &draft, json!({ a("II016"): "false" }));
        let page: Vec<&str> = atcs
            .into_iter()
            .filter(|c| cleared["values"][a(c)] == "true")
            .collect();
        assert!(page.is_empty(), "untick clears Item 7: {page:?}");
        assert!(atc_printed(&cleared["draft"]).is_empty());
    }

    #[test]
    fn screen_form_open_builds_a_new_draft_with_values_and_locks() {
        setup();
        // Sync half (main thread, reads the DB), then the future.
        let future = module()
            .begin(
                "screen_form_open",
                &args(vec![TIN.into(), "1601C".into(), YEAR.into(), 3.into()]),
            )
            .expect("sync half");
        let opened = to_json(&block_on(future).expect("future"));
        assert_eq!(opened["form_code"], "1601C");
        assert_eq!(opened["period"], 3);
        assert_eq!(opened["status"], "Draft");
        assert_eq!(opened["editable"], true);
        assert_eq!(opened["draft"]["tin"], TIN);
        assert_eq!(opened["draft"]["month"], 3);
        assert!(
            opened["values"]["frm1601c:txtTaxpayerName"]
                .as_str()
                .is_some_and(|name| name.contains("EXAMPLE TRADING CORP"))
        );
        let locks = &opened["locks"];
        assert!(
            locks["frm1601c:txtMonth"]
                .as_str()
                .unwrap()
                .contains("reopen")
        );
        assert!(
            locks["frm1601c:txtTax21"]
                .as_str()
                .unwrap()
                .contains("computed")
        );
        assert!(
            locks["frm1601c:txtRDOCode"]
                .as_str()
                .unwrap()
                .contains("profile")
        );
        assert!(locks.get("frm1601c:txtTax14").is_none());
        assert_error_keys_on_screen("1601C", &opened["errors"]);

        // Wrong period, unknown form, unknown TIN: refused in the sync half.
        let refuse =
            |values: Vec<HostValue>| module().begin("screen_form_open", &args(values)).err();
        assert!(refuse(vec![TIN.into(), "1601C".into(), YEAR.into(), 13.into()]).is_some());
        assert!(refuse(vec![TIN.into(), "1601X".into(), YEAR.into(), 1.into()]).is_some());
        assert!(
            refuse(vec![
                "999999999".into(),
                "1601C".into(),
                YEAR.into(),
                1.into()
            ])
            .is_some()
        );
    }

    /// A choice the return cannot hold unanswered is refused by name; the
    /// answer stays and the fill's edits are still taken.
    #[test]
    fn screen_form_fill_refuses_to_forget_a_required_choice() {
        setup();
        let opened = open("1601C", 3);
        let answered = fill(
            "1601C",
            &opened["draft"],
            json!({"frm1601c:TaxWithheld_1": "true"}),
        );
        let key = "frm1601c:TaxWithheld";
        let filled = call(
            "screen_form_fill",
            vec![
                "1601C".into(),
                json(answered["draft"].clone()),
                json(json!({"frm1601c:txtTax14": "50,000.00"})),
                json(json!([])),
                json(json!([key])),
            ],
        )
        .unwrap_or_else(|error| panic!("the fill is taken: {error}"));
        let why = filled["rejected"][key].as_str().unwrap_or_default();
        assert!(why.contains("cannot be left unanswered"), "{filled}");
        assert_eq!(filled["values"]["frm1601c:TaxWithheld_1"], "true");
        assert_eq!(amount(&filled["values"], "frm1601c:txtTax14"), 50_000.0);
    }

    #[test]
    fn screen_form_fill_applies_edits_and_rejects_bad_ones() {
        setup();
        let opened = open("1601C", 3);
        let filled = fill(
            "1601C",
            &opened["draft"],
            json!({
                "frm1601c:TaxWithheld_1": "true",
                "frm1601c:txtTax14": "50,000.00",
                "frm1601c:txtTax15": "abc",
                "frm1601c:txtTax21": "1",
                "frm1601c:txtMonth": "4",
            }),
        );
        let values = &filled["values"];
        assert_eq!(values["frm1601c:TaxWithheld_1"], "true");
        assert_eq!(values["frm1601c:TaxWithheld_2"], "false");
        assert_eq!(amount(values, "frm1601c:txtTax14"), 50_000.0);
        // Computed boxes follow the edit.
        assert_eq!(amount(values, "frm1601c:txtTax22"), 50_000.0);
        let rejected = filled["rejected"].as_object().unwrap();
        let mut keys: Vec<&str> = rejected.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "frm1601c:txtMonth",
                "frm1601c:txtTax15",
                "frm1601c:txtTax21"
            ]
        );
        // A rejected edit leaves its field as it was.
        assert_eq!(filled["draft"]["month"], 3);
        assert_eq!(amount(values, "frm1601c:txtTax15"), 0.0);

        // A return that left Draft takes no edits.
        let mut queued = filled["draft"].clone();
        queued["status"] = json!("Queued");
        let refused = fill("1601C", &queued, json!({"frm1601c:txtTax14": "1"}));
        assert!(refused["rejected"]["frm1601c:txtTax14"].is_string());
    }

    #[test]
    fn screen_form_validate_reports_errors_with_schema_keys() {
        setup();
        let opened = open("0619E", 5);
        let filled = fill(
            "0619E",
            &opened["draft"],
            json!({"frm0619E:optWithheld:Y": "true"}),
        );
        let future = module()
            .begin(
                "screen_form_validate",
                &args(vec!["0619E".into(), json(filled["draft"].clone())]),
            )
            .expect("sync half");
        let validated = to_json(&block_on(future).expect("future"));
        let errors = validated["errors"].as_array().unwrap();
        assert!(
            !errors.is_empty(),
            "a withheld return with no remittance fails"
        );
        assert!(
            errors
                .iter()
                .any(|error| !error["keys"].as_array().unwrap().is_empty()),
            "{errors:?}"
        );
        assert_error_keys_on_screen("0619E", &validated["errors"]);
        assert!(validated["values"]["frm0619E:optWithheld:Y"] == "true");
        assert!(
            module()
                .begin(
                    "screen_form_validate",
                    &args(vec!["0619E".into(), "x".into()])
                )
                .is_err()
        );
    }

    #[test]
    fn screen_form_save_saves_drafts_and_refuses_filed_returns() {
        setup();
        let opened = open("1601C", 2);
        let filled = fill(
            "1601C",
            &opened["draft"],
            json!({"frm1601c:txtTax14": "1000"}),
        );
        let saved = save("1601C", &filled["draft"]);
        assert!(saved["id"].as_i64().is_some_and(|id| id > 0));
        assert_eq!(saved["status"], "Draft");
        assert_eq!(saved["draft"]["id"], saved["id"]);

        let mut queued = saved["draft"].clone();
        queued["status"] = json!("Queued");
        assert!(call("screen_form_save", vec!["1601C".into(), json(queued)]).is_err());
    }

    #[test]
    fn screen_form_save_expected_guards_against_newer_values() {
        setup();
        let opened = open("1601C", 2);
        let filled = fill(
            "1601C",
            &opened["draft"],
            json!({"frm1601c:txtTax14": "1000"}),
        );
        let saved = save("1601C", &filled["draft"]);
        let matching = call(
            "screen_form_save",
            vec![
                "1601C".into(),
                json(saved["draft"].clone()),
                json(saved["draft"].clone()),
            ],
        )
        .expect("a save with matching expected values succeeds");
        let newer_fill = fill(
            "1601C",
            &matching["draft"],
            json!({"frm1601c:txtTax14": "2000"}),
        );
        let newer = save("1601C", &newer_fill["draft"]);

        let error = call(
            "screen_form_save",
            vec![
                "1601C".into(),
                json(saved["draft"].clone()),
                json(matching["draft"].clone()),
            ],
        )
        .expect_err("a save with stale expected values is refused");
        assert!(
            error.message().starts_with("changed since Continue:"),
            "{error}"
        );
        let stored = with_database(|db| {
            stored_return(db, AgentFormKind::Form1601C, &newer["draft"]).map_err(HostError::new)
        })
        .expect("the stored return can be read")
        .expect("the newer return remains stored");
        let stored_values = values_json(AgentFormKind::Form1601C, &stored).unwrap();
        let newer_values = values_json(AgentFormKind::Form1601C, &newer["draft"]).unwrap();
        assert_eq!(
            stored_values["frm1601c:txtTax14"],
            newer_values["frm1601c:txtTax14"]
        );

        let legacy = save("1601C", &saved["draft"]);
        let legacy_values = values_json(AgentFormKind::Form1601C, &legacy["draft"]).unwrap();
        let stored = with_database(|db| {
            stored_return(db, AgentFormKind::Form1601C, &legacy["draft"]).map_err(HostError::new)
        })
        .expect("the stored return can be read")
        .expect("the legacy save remains stored");
        let stored_values = values_json(AgentFormKind::Form1601C, &stored).unwrap();
        assert_eq!(
            stored_values["frm1601c:txtTax14"],
            legacy_values["frm1601c:txtTax14"]
        );
    }

    #[test]
    fn every_form_opens() {
        setup();
        let mut failures = Vec::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let period = match bir_core::forms::find_form(code).map(|form| &form.frequency) {
                Some(FilingFrequency::Annual) => 0,
                _ => 1,
            };
            match call_async(
                "screen_form_open",
                vec![TIN.into(), code.into(), YEAR.into(), period.into()],
            ) {
                Ok(opened) => {
                    assert_eq!(opened["status"], "Draft", "{code}");
                    assert!(
                        opened["values"].as_object().is_some_and(|v| !v.is_empty()),
                        "{code}"
                    );
                    assert_error_keys_on_screen(code, &opened["errors"]);
                }
                Err(error) => failures.push(format!("{code}: {error}")),
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    fn page_period_of(code: &str) -> i64 {
        match bir_core::forms::find_form(code).map(|form| &form.frequency) {
            Some(FilingFrequency::Annual) => 0,
            _ => 1,
        }
    }

    /// The year a Form library sample is built for (next year).
    fn sample_year() -> i64 {
        use chrono::Datelike;
        i64::from(chrono::Local::now().year()) + 1
    }

    fn sample(code: &str) -> Value {
        call_async("screen_form_sample", vec![TIN.into(), code.into()])
            .unwrap_or_else(|error| panic!("{code} opens as a sample: {error}"))
    }

    fn open_for(tin: &str, code: &str, year: i64, period: i64) -> Value {
        call_async(
            "screen_form_open",
            vec![tin.into(), code.into(), year.into(), period.into()],
        )
        .unwrap_or_else(|error| panic!("{code} opens: {error}"))
    }

    fn fill_unlocked(code: &str, draft: &Value, edits: Value, unlocked: &[&str]) -> Value {
        call(
            "screen_form_fill",
            vec![
                code.into(),
                json(draft.clone()),
                json(edits),
                json(json!(unlocked)),
            ],
        )
        .unwrap_or_else(|error| panic!("{code} fills: {error}"))
    }

    fn strings(value: &Value) -> BTreeSet<String> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect()
    }

    /// Every on-screen key with its schema type (fields and table cells).
    fn screen_types(code: &str) -> Vec<(String, String)> {
        let form = schema_entry(code).expect("schema entry");
        let mut out = Vec::new();
        let items = form["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|part| part["items"].as_array().into_iter().flatten());
        for item in items {
            for field in item["f"].as_array().into_iter().flatten() {
                out.push((
                    field["k"].as_str().unwrap_or("").to_string(),
                    field["t"].as_str().unwrap_or("").to_string(),
                ));
            }
            let cols = item["cols"].as_array();
            for row in item["keys"].as_array().into_iter().flatten() {
                for (c, key) in row.as_array().into_iter().flatten().enumerate() {
                    let t = cols
                        .and_then(|cols| cols.get(c))
                        .and_then(|col| col["t"].as_str())
                        .unwrap_or("");
                    out.push((key.as_str().unwrap_or("").to_string(), t.to_string()));
                }
            }
        }
        out
    }

    /// Table cells of the schema (`it.keys`).
    fn table_cells(code: &str) -> BTreeSet<String> {
        let form = schema_entry(code).expect("schema entry");
        form["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|part| part["items"].as_array().into_iter().flatten())
            .flat_map(|item| item["keys"].as_array().into_iter().flatten())
            .flat_map(|row| row.as_array().into_iter().flatten())
            .filter_map(|key| key.as_str().map(str::to_string))
            .collect()
    }

    /// Rule 1: the period and date boxes the form findings saw filled on a
    /// Form library opening (`docs/form-findings/<CODE>/findings.json`, R1).
    /// 1702EX's prior-year excess credits and 1707's total collection are
    /// amounts and 1702RT's item 10 is the date of incorporation: they keep
    /// their values.
    const LIBRARY_PERIOD_BOXES: &[(&str, &[&str])] = &[
        (
            "0605",
            &["frm0605:itemYearEndMonth", "frm0605:txtYearEnded"],
        ),
        (
            "0619E",
            &[
                "frm0619E:txtMonth",
                "frm0619E:txtYear",
                "frm0619E:txtDueMonth",
                "frm0619E:txtDueDay",
                "frm0619E:txtDueYear",
            ],
        ),
        (
            "0619F",
            &[
                "frm0619F:txtMonth",
                "frm0619F:txtYear",
                "frm0619F:txtDueMonth",
                "frm0619F:txtDueDay",
                "frm0619F:txtDueYear",
            ],
        ),
        (
            "1600PT",
            &["frm1600PT:txtPg1I1Month", "frm1600PT:txtPg1I1Year"],
        ),
        (
            "1600VT",
            &["frm1600VT:txtPg1I1Month", "frm1600VT:txtPg1I1Year"],
        ),
        (
            "1600WP",
            &[
                "frm1600WP:DateWithholdingMonth",
                "frm1600WP:DateWithholdingDay",
                "frm1600WP:DateWithholdingYear",
                "frm1600WP:DateWithholdingToMonth",
                "frm1600WP:DateWithholdingToDay",
                "frm1600WP:DateWithholdingToYear",
            ],
        ),
        ("1601C", &["frm1601c:txtMonth", "frm1601c:txtYear"]),
        ("1601EQ", &["frm1601EQ:txtYear"]),
        ("1601FQ", &["frm1601FQ:txtYear", "frm1601FQ:OptQuarter1"]),
        ("1602Q", &["frm1602Q:txtYear", "frm1602Q:qtr_1"]),
        ("1603Q", &["frm1603Q:txtYear", "frm1603Q:optQuarter1"]),
        ("1604C", &["frm1604c:txtYear"]),
        ("1604E", &["frm1604e:txtYear"]),
        ("1604F", &["frm1604f:txtYear"]),
        (
            "1606",
            &[
                "frm1606:txtDateMonth",
                "frm1606:txtDateDay",
                "frm1606:txtDateYear",
            ],
        ),
        ("1700", &["frm1700:txtPg1I1Year"]),
        (
            "1701",
            &[
                "frm1701:txtPg1I1Month",
                "frm1701:txtPg1I1Year",
                "frm1701:rdoPg1I3ShortPeriodNo",
            ],
        ),
        (
            "1701A",
            &[
                "frm1701A:txtMonth",
                "frm1701A:txtYear",
                "frm1701A:optShortPeriod_2",
            ],
        ),
        (
            "1701MS",
            &[
                "frm1701MS:txtMonthNo1",
                "frm1701MS:txtYearNo1",
                "frm1701MS:txtReturnPeriodNoNo3",
            ],
        ),
        ("1701Q", &["frm1701q:txtYear", "frm1701q:DateQuarter_1"]),
        (
            "1702EX",
            &[
                "frm1702EX:ddlPg1I2Date",
                "frm1702EX:txtPg1I2YearEnd",
                "frm1702EX:rdoPg1I4ShortPeriodNo",
            ],
        ),
        (
            "1702MX",
            &[
                "frm1702MX:ddlPg1I2Date",
                "frm1702MX:txtPg1I2YearEnd",
                "frm1702MX:rdoPg1I4ShortPeriodNo",
            ],
        ),
        (
            "1702Q",
            &[
                "frm1702q:rbYrEndMonth",
                "frm1702q:txtYrEndYear",
                "frm1702q:rbQuarter_1",
            ],
        ),
        (
            "1702RT",
            &[
                "frm1702RT:ddlPg1I2Month",
                "frm1702RT:txtPg1I2Year",
                "frm1702RT:rdoPg1I4ShortPeriodNo",
            ],
        ),
        (
            "1706",
            &[
                "frm1706:txtDateMonth",
                "frm1706:txtDateDay",
                "frm1706:txtDateYear",
            ],
        ),
        ("1707", &["frm1707:txtPg1I1Year"]),
        (
            "1707A",
            &[
                "frm1707Av2021:txtI1YearEndMonth",
                "frm1707Av2021:txtI1YearEndDay",
                "frm1707Av2021:txtI1YearEndYear",
            ],
        ),
        ("2000", &["frm2000:txtMonth", "frm2000:txtYear"]),
        (
            "2200A",
            &[
                "frm2200Av2020:txtDateMonth",
                "frm2200Av2020:txtDateDay",
                "frm2200Av2020:txtDateYear",
            ],
        ),
        (
            "2200AN",
            &[
                "frm2200ANv2018:txtMonth",
                "frm2200ANv2018:txtDate",
                "frm2200ANv2018:txtYear",
            ],
        ),
        (
            "2200C",
            &[
                "frm2200C:txtPg1I1Month",
                "frm2200C:txtPg1I1Day",
                "frm2200C:txtPg1I1Year",
            ],
        ),
        (
            "2200M",
            &[
                "frm2200M:txtPg1I1Month",
                "frm2200M:txtPg1I1Day",
                "frm2200M:txtPg1I1Year",
            ],
        ),
        (
            "2200P",
            &[
                "frm2200P:txtPg1I1Month",
                "frm2200P:txtPg1I1Day",
                "frm2200P:txtPg1I1Year",
            ],
        ),
        ("2200S", &["frm2200S:txtMonth1", "frm2200S:txtDate"]),
        (
            "2200T",
            &[
                "frm2200Tv2020:txtDateMonth",
                "frm2200Tv2020:txtDateDay",
                "frm2200Tv2020:txtDateYear",
            ],
        ),
        ("2550M", &["frm2550m:RtnYear", "frm2550m:txtYear"]),
        (
            "2550Q",
            &[
                "frm2550qv2024:selectedMonthNo2",
                "frm2550qv2024:txtYearNo2",
                "frm2550qv2024:OptQuarter1",
                "frm2550qv2024:RtnPeriodFromNo4",
                "frm2550qv2024:RtnPeriodToNo4",
            ],
        ),
        (
            "2551Q",
            &[
                "frm2551Qv2018:rtnMonth",
                "frm2551Qv2018:txtYear",
                "frm2551Qv2018:qtr_1",
            ],
        ),
        ("2552", &["frm2552:txtPg1I1Year"]),
        (
            "2553",
            &["frm2553:itemYearEndMonth", "frm2553:txtYearEnded"],
        ),
    ];

    /// Draft path leaves that name the return's period: a box bound to one
    /// shows blank in a sample. Written out here rather than derived, so the
    /// test does not share the host's own rule.
    const PERIOD_LEAVES: &[&str] = &[
        "year",
        "taxable_year",
        "month",
        "quarter",
        "day",
        "transaction_year",
        "transaction_month",
        "transaction_day",
        "transaction_date",
        "year_end_month",
        "year_end_day",
        "year_end_year",
        "is_short_period",
        "due_day",
    ];

    #[test]
    fn library_sample_shows_blank_period_and_date_boxes_on_every_form() {
        setup();
        let mut failures = Vec::new();
        let mut period_boxes = 0;
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let def = kind.definition();
            let opened = sample(code);
            assert_eq!(opened["sample"], true, "{code}");
            assert_eq!(opened["editable"], true, "{code}");
            assert!(opened["stored_period"].is_null(), "{code}");
            assert!(
                opened["draft"]["id"].is_null(),
                "{code}: a sample is no stored row"
            );
            assert_eq!(
                strings(&opened["draft"][SAMPLE_MARK]["blank"]),
                strings(&opened["blank"]),
                "{code}: the draft carries the sample mark and its blank boxes"
            );
            assert_error_keys_on_screen(code, &opened["errors"]);
            let blank = strings(&opened["blank"]);
            let profile = strings(&opened["profile"]);
            for key in &blank {
                let shown = opened["values"][key].as_str().unwrap_or("");
                if !shown.is_empty() {
                    failures.push(format!("{code}: {key} = {shown}"));
                }
            }
            // Every box bound to a period path, and every identity box
            // other than the TIN, is blank.
            for (key, _) in screen_types(code) {
                let bound = def.bindings.get(&key).or_else(|| {
                    def.box_def(&key)
                        .and_then(|entry| entry.group.as_deref())
                        .and_then(|group| def.bindings.get(group))
                });
                let Some(bound) = bound else {
                    continue;
                };
                let paths: Vec<&str> = match &bound.binding {
                    Binding::Text { path, .. }
                    | Binding::Amount { path, .. }
                    | Binding::Whole { path, .. } => vec![path],
                    Binding::Choice { options } => options
                        .iter()
                        .flat_map(|option| option.set.keys().map(String::as_str))
                        .collect(),
                };
                let leaf = |path: &str| path.rsplit('/').next().unwrap_or("").to_string();
                let period = paths
                    .iter()
                    .any(|path| PERIOD_LEAVES.contains(&leaf(path).as_str()))
                    || (bound.lock == Some(agent::Lock::Identity)
                        && !paths.iter().any(|path| path.contains("tin")));
                if period {
                    period_boxes += 1;
                    let shown = opened["values"][&key].as_str().unwrap_or("");
                    if !shown.is_empty() {
                        failures.push(format!("{code}: period box {key} = {shown}"));
                    }
                }
            }
            // Not too much: amounts, profile boxes and the taxpayer's own
            // dates keep their values.
            for key in &blank {
                let money = matches!(
                    def.bindings.get(key).map(|bound| &bound.binding),
                    Some(Binding::Amount { .. })
                );
                let own_date = ["birth", "incorporat", "start"]
                    .iter()
                    .any(|word| key.to_ascii_lowercase().contains(word));
                if money || profile.contains(key) || own_date {
                    failures.push(format!("{code}: {key} should keep its value"));
                }
            }
            let regular = open(code, page_period_of(code));
            for key in &profile {
                if opened["values"][key] != regular["values"][key] {
                    failures.push(format!(
                        "{code}: profile box {key} = {} in the sample, {} on a return",
                        opened["values"][key], regular["values"][key]
                    ));
                }
            }
            // A year the sample was never given is not judged: no message
            // names a blank box.
            for error in opened["errors"].as_array().unwrap() {
                let keys = strings(&error["keys"]);
                assert!(
                    keys.iter().all(|key| !blank.contains(key)),
                    "{code}: {error}"
                );
            }
        }
        assert!(period_boxes > 80, "{period_boxes} period boxes checked");
        for (code, keys) in LIBRARY_PERIOD_BOXES {
            let opened = sample(code);
            let blank = strings(&opened["blank"]);
            for key in *keys {
                if !blank.contains(*key) || opened["values"][*key].as_str() != Some("") {
                    failures.push(format!("{code}: {key} = {}", opened["values"][*key]));
                }
            }
        }
        // The taxpayer's own dates (birth, incorporation) stay in a sample.
        for (code, key) in [
            ("1700", "frm1700:txtPg1I9BirthDate"),
            ("1701", "frm1701:txtPg1I10BirthDate"),
            ("1702RT", "frm1702RT:txtPg1Pt1I10"),
            ("1702EX", "frm1702EX:txtPg1Pt1I10DateofIncorporation"),
            ("1702MX", "frm1702MX:txtPg1Pt1I8"),
        ] {
            let regular = open(code, page_period_of(code));
            let shown = regular["values"][key].as_str().unwrap_or("");
            // 1702MX does not copy the profile's start date into item 8
            // (its own group's fix); it must still not be blanked.
            assert!(
                code == "1702MX" || shown.contains("1980") || shown.contains("2015"),
                "{code}: {key} = `{shown}` from the profile"
            );
            assert_eq!(sample(code)["values"][key], shown, "{code}: {key} stays");
        }
        // Answers that only name a period stay: the Calendar of "For the".
        for (code, key) in [
            ("2551Q", "frm2551Qv2018:forThe_1"),
            ("1702Q", "frm1702q:rbForClndrFscl_1"),
            ("1702EX", "frm1702EX:rdoPg1I1Calendar"),
        ] {
            let opened = sample(code);
            assert!(!strings(&opened["blank"]).contains(key), "{code}: {key}");
            let regular = open(code, page_period_of(code));
            assert_eq!(
                opened["values"][key], regular["values"][key],
                "{code}: {key}"
            );
        }
        assert!(failures.is_empty(), "{failures:#?}");
        // The returns the findings saw a future-year message on.
        for (code, said) in [
            ("1701MS", "Future filing"),
            ("1702EX", "cannot be greater"),
            ("1707A", "future date"),
        ] {
            let opened = sample(code);
            for error in opened["errors"].as_array().unwrap() {
                let message = error["message"].as_str().unwrap_or("");
                assert!(!message.contains(said), "{code}: {message}");
            }
        }
        // A form opened for a taxpayer's return keeps its period.
        let opened = open("2551Q", 3);
        assert_eq!(opened["sample"], false);
        assert_eq!(opened["values"]["frm2551Qv2018:txtYear"], "2026");
        assert!(strings(&opened["blank"]).is_empty());
        assert!(opened["draft"].get(SAMPLE_MARK).is_none());
    }

    /// Numeric draft fields whose name says penalty or amount payable.
    fn penalty_amounts(value: &Value, path: &str, out: &mut Vec<(String, f64)>) {
        match value {
            Value::Object(object) => {
                for (key, value) in object {
                    let path = format!("{path}/{key}");
                    let name = key.to_ascii_lowercase();
                    if let Some(number) = value.as_f64()
                        && !name.contains("version")
                        && [
                            "surcharge",
                            "interest",
                            "compromise",
                            "penalt",
                            "amount_payable",
                        ]
                        .iter()
                        .any(|word| name.contains(word))
                    {
                        out.push((path.clone(), number));
                    }
                    penalty_amounts(value, &path, out);
                }
            }
            Value::Array(list) => {
                for (index, value) in list.iter().enumerate() {
                    penalty_amounts(value, &format!("{path}/{index}"), out);
                }
            }
            _ => {}
        }
    }

    /// What a filer types into a sample's period parts for a period.
    fn typed_parts(code: &str, year: u16, month: u8, day: u8, quarter: u8) -> Value {
        let kind = kind_of(code).unwrap();
        let mut parts = Map::new();
        for (key, part) in sample_period_parts(kind) {
            let value = match part {
                PeriodPart::Year => year.to_string(),
                PeriodPart::Month => format!("{month:02}"),
                PeriodPart::YearEndMonth => "12".to_string(),
                PeriodPart::Day => format!("{day:02}"),
                PeriodPart::Quarter(n) => (n == quarter).to_string(),
                PeriodPart::Date => format!("{month:02}/{day:02}/{year}"),
            };
            parts.insert(key, Value::String(value));
        }
        Value::Object(parts)
    }

    fn sample_period(tin: &str, code: &str, parts: Value) -> Value {
        call_async(
            "screen_form_sample_period",
            vec![tin.into(), code.into(), json(parts)],
        )
        .unwrap_or_else(|error| panic!("{code} takes a period: {error}"))
    }

    #[test]
    fn every_period_part_is_typeable_in_a_sample_on_every_form() {
        setup();
        let mut quarters = 0;
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let opened = sample(code);
            let parts: Vec<(String, String)> = opened["period_parts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    (
                        p["key"].as_str().unwrap().to_string(),
                        p["part"].as_str().unwrap().to_string(),
                    )
                })
                .collect();
            let has = |name: &str| parts.iter().any(|(_, part)| part == name);
            // Every form names its year, by itself or in a whole date.
            assert!(has("year") || has("date"), "{code}: {parts:?}");
            match bir_core::forms::find_form(code).map(|form| form.frequency.clone()) {
                Some(FilingFrequency::Monthly) => {
                    assert!(
                        has("month") || has("date"),
                        "{code}: monthly needs its month"
                    )
                }
                Some(FilingFrequency::Quarterly) => {
                    assert!(
                        has("quarter") || has("month"),
                        "{code}: quarterly needs its quarter"
                    )
                }
                _ => {}
            }
            quarters += parts.iter().filter(|(_, part)| part == "quarter").count();
            let blank = strings(&opened["blank"]);
            for (key, _) in &parts {
                // A page input: open (radios and tick boxes too), blank, held.
                assert!(
                    opened["locks"].get(key).is_none(),
                    "{code}: {key} is typeable"
                );
                assert!(blank.contains(key), "{code}: {key} starts blank");
                let shown = opened["values"][key].as_str().unwrap_or("");
                assert!(shown.is_empty(), "{code}: {key} = {shown}");
            }
            assert_eq!(opened["period_set"], false, "{code}");
        }
        assert!(quarters >= 35, "{quarters} quarter boxes");
    }

    /// Every string and number in `value` that carries `year`.
    fn year_traces(value: &Value, year: i64, path: &str, out: &mut Vec<String>) {
        match value {
            Value::Object(object) => {
                for (key, value) in object {
                    year_traces(value, year, &format!("{path}/{key}"), out);
                }
            }
            Value::Array(list) => {
                for (index, value) in list.iter().enumerate() {
                    year_traces(value, year, &format!("{path}/{index}"), out);
                }
            }
            Value::String(text) => {
                // A timestamp's digits can spell the year by accident —
                // "...T14:48:13.202738+00:00" is no trace of 2027 — so a
                // string that parses as a date or timestamp is a trace only
                // when its own year is the placeholder's.
                use chrono::Datelike;
                let stamp_year = chrono::DateTime::parse_from_rfc3339(text)
                    .map(|stamp| stamp.year())
                    .or_else(|_| {
                        chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").map(|date| date.year())
                    });
                let traced = match stamp_year {
                    Ok(stamped) => i64::from(stamped) == year,
                    Err(_) => text.contains(&year.to_string()),
                };
                if traced {
                    out.push(format!("{path} = {text}"));
                }
            }
            Value::Number(number) if number.as_i64() == Some(year) => {
                out.push(format!("{path} = {number}"))
            }
            _ => {}
        }
    }

    /// The heaviest host paths fit a small stack on every form. A debug
    /// build keeps every match arm's locals in the dispatcher's frame, which
    /// once made one per-form dispatcher over a megabyte and overflowed the
    /// Windows test threads (2 MB); the arms now run out of line. Here each
    /// form opens, takes a complete sample period, fills, saves, queues and
    /// prints (its print map and filled sheet) on a 1 MB thread.
    #[test]
    fn every_forms_host_paths_fit_a_one_megabyte_stack() {
        let run = std::thread::Builder::new()
            .name("one-megabyte-stack".into())
            .stack_size(1024 * 1024)
            .spawn(|| {
                setup();
                let mut done = Vec::new();
                for kind in AgentFormKind::all() {
                    let code = kind.form_code();
                    let period = page_period_of(code);
                    let opened = open(code, period);
                    let answer = sample_period(TIN, code, typed_parts(code, 2024, 3, 15, 1));
                    assert_eq!(answer["complete"], true, "{code}");
                    let filled = fill(code, &opened["draft"], json!({}));
                    let saved = save(code, &filled["draft"]);
                    // Queued or refused on validation: either way it returns.
                    let _ = match kind {
                        AgentFormKind::Queueable(_) => call(
                            "screen_form_queue",
                            vec![code.into(), json(saved["draft"].clone())],
                        ),
                        _ => call(
                            "queue_form_draft",
                            vec![TIN.into(), code.into(), YEAR.into(), period.into()],
                        ),
                    };
                    let slug = crate::bir_module::print_slug_for(code).expect("a print sheet");
                    let (fields, _, _) =
                        with_database(|db| print_map(db, kind, &saved["draft"])).unwrap();
                    bir_print::frozen_html::filled_document(slug, &fields).expect("prints");
                    done.push(code);
                }
                done.len()
            })
            .expect("a thread");
        assert_eq!(
            run.join().expect("no stack overflow"),
            AgentFormKind::all().len()
        );
    }

    #[test]
    fn a_complete_period_rebuilds_a_fresh_sample_with_no_placeholder_trace_on_every_form() {
        setup();
        let placeholder = sample_year();
        let mut failures = Vec::new();
        let mut compared = 0;
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let opened = sample(code);
            // Its placeholder period is there to find in the first place.
            let mut before = Vec::new();
            year_traces(&opened["draft"], placeholder, "", &mut before);
            assert!(
                !before.is_empty(),
                "{code}: the placeholder is in the first draft"
            );

            let answer = sample_period(TIN, code, typed_parts(code, 2024, 3, 15, 1));
            assert_eq!(answer["complete"], true, "{code}: {answer}");
            assert!(
                answer.get("existing").is_none(),
                "{code}: no stored return yet"
            );
            let rebuilt = &answer["sample"];
            assert_eq!(rebuilt["period_set"], true, "{code}");
            assert!(
                strings(&rebuilt["blank"]).is_empty(),
                "{code}: nothing held"
            );
            assert!(rebuilt["needs"].as_object().unwrap().is_empty(), "{code}");
            let mut traces = Vec::new();
            year_traces(&rebuilt["draft"], placeholder, "", &mut traces);
            if !traces.is_empty() {
                failures.push(format!("{code}: {traces:?}"));
            }
            // No message is held once the period is set: the page gets what
            // validation says of the rebuilt draft.
            let validated = call_async(
                "screen_form_validate",
                vec![code.into(), json(rebuilt["draft"].clone())],
            )
            .unwrap();
            assert_eq!(
                validated["errors"], rebuilt["errors"],
                "{code}: nothing held"
            );
            // Built as a return for that period is: due dates and every
            // period-derived line agree, where no typed day or date moved them.
            let parts = sample_period_parts(kind);
            let wrote_more = parts
                .iter()
                .any(|(_, part)| matches!(part, PeriodPart::Day | PeriodPart::Date));
            if !wrote_more {
                let regular = open_for(
                    TIN,
                    code,
                    rebuilt["year"].as_i64().unwrap(),
                    rebuilt["period"].as_i64().unwrap(),
                );
                let part_keys: BTreeSet<&String> = parts.iter().map(|(key, _)| key).collect();
                for (key, value) in regular["values"].as_object().unwrap() {
                    if part_keys.contains(key) {
                        continue;
                    }
                    if rebuilt["values"][key] != *value {
                        failures.push(format!(
                            "{code}: {key} = {} in the sample, {value} on the return",
                            rebuilt["values"][key]
                        ));
                    }
                }
                compared += 1;
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
        assert!(compared > 20, "{compared} forms compared with a return");
    }

    #[test]
    fn an_incomplete_period_is_only_that() {
        setup();
        let answer = sample_period(TIN, "1601C", json!({"frm1601c:txtYear": "2024"}));
        assert_eq!(answer, json!({"complete": false}));
        let answer = sample_period(TIN, "2551Q", json!({"frm2551Qv2018:txtYear": "2024"}));
        assert_eq!(
            answer,
            json!({"complete": false}),
            "a quarterly needs its quarter"
        );
    }

    #[test]
    fn a_complete_period_finds_the_stored_return() {
        setup();
        let existing =
            |code: &str, parts: Value| sample_period(TIN, code, parts)["existing"].clone();
        // Monthly: the same month and year.
        let saved = save("1601C", &open_for(TIN, "1601C", 2024, 3)["draft"]);
        let found = existing("1601C", typed_parts("1601C", 2024, 3, 1, 1));
        assert_eq!(found["year"], 2024);
        assert_eq!(found["period"], 3);
        assert_eq!(found["label"], "March 2024");
        assert_eq!(found["status"], "Draft");
        assert!(found.get("updated_at").is_some() && found.get("total_payable").is_some());
        let _ = saved;
        assert!(
            existing("1601C", typed_parts("1601C", 2024, 4, 1, 1)).is_null(),
            "April is new"
        );
        assert!(
            existing("1601C", typed_parts("1601C", 2023, 3, 1, 1)).is_null(),
            "2023 is new"
        );
        // Monthly with a day: the day does not matter.
        save("1600WP", &open_for(TIN, "1600WP", 2024, 3)["draft"]);
        let found = existing("1600WP", typed_parts("1600WP", 2024, 3, 20, 1));
        assert_eq!(found["label"], "March 2024", "{found}");
        // Monthly, rows keyed by date (2200AN): any day of the month.
        save("2200AN", &open_for(TIN, "2200AN", 2024, 3)["draft"]);
        let found = existing("2200AN", typed_parts("2200AN", 2024, 3, 20, 1));
        assert!(found.is_object(), "2200AN March 2024 found by month");
        assert!(existing("2200AN", typed_parts("2200AN", 2024, 4, 20, 1)).is_null());
        // Quarterly: the quarter ticked, and the year.
        save("2551Q", &open_for(TIN, "2551Q", 2024, 1)["draft"]);
        let found = existing("2551Q", typed_parts("2551Q", 2024, 1, 1, 1));
        assert_eq!(found["label"], "Q1 2024");
        assert!(
            existing("2551Q", typed_parts("2551Q", 2024, 1, 1, 2)).is_null(),
            "Q2 is new"
        );
        // Annual: the year.
        save("1701", &open_for(TIN, "1701", 2024, 0)["draft"]);
        assert_eq!(
            existing("1701", typed_parts("1701", 2024, 12, 31, 1))["label"],
            "2024"
        );
        // Per transaction, keyed by its date (2000OT): that date.
        // A sample rebuilt for 03/15/2024 is the return for that date; store
        // one built the same way, then type the date again.
        let built = sample_period(TIN, "2000OT", typed_parts("2000OT", 2024, 3, 15, 1));
        let mut draft = built["sample"]["draft"].clone();
        draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
        let identity =
            agent::identity(AgentFormKind::from_code("2000OT").unwrap(), &draft).unwrap();
        assert_eq!(
            identity.period,
            FilingPeriod::OpenEnded(315),
            "keyed by its date"
        );
        save("2000OT", &draft);
        let found = existing("2000OT", typed_parts("2000OT", 2024, 3, 15, 1));
        assert_eq!(found["label"], "03/15/2024", "{found}");
        assert!(existing("2000OT", typed_parts("2000OT", 2024, 3, 16, 1)).is_null());
    }

    /// Decided 2026-10-17: a form filed "As needed" and keyed by its
    /// transaction date matches a stored return by that exact date; a
    /// monthly form keeps matching by month and year, whatever the day. On
    /// every form whose period parts include a day, entry-numbered forms
    /// included, a return stored for 03/15/2024 is found on 03/15; on 03/16
    /// a monthly form finds it and a per-transaction form builds a fresh
    /// sample, the second transaction of the month (an entry-numbered form
    /// saves it as a new entry, found again by its date); April is new.
    #[test]
    fn a_transaction_date_matches_exactly_and_a_month_by_month() {
        setup();
        let mut exact = Vec::new();
        let mut by_month = Vec::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let has_day = sample_period_parts(kind)
                .iter()
                .any(|(_, part)| matches!(part, PeriodPart::Day | PeriodPart::Date));
            if !has_day {
                continue;
            }
            let numbered = NUMBERED_FORMS.contains(&code);
            let built = sample_period(TIN, code, typed_parts(code, 2024, 3, 15, 1));
            let mut draft = built["sample"]["draft"].clone();
            draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
            let first = save(code, &draft)["id"].clone();
            let same = sample_period(TIN, code, typed_parts(code, 2024, 3, 15, 1));
            assert!(
                same["existing"].is_object(),
                "{code}: the same date: {same}"
            );
            assert_eq!(
                opens_of(code, &same["opens"])["draft"]["id"],
                first,
                "{code}: the offer opens that very return"
            );
            let next_day = sample_period(TIN, code, typed_parts(code, 2024, 3, 16, 1));
            if next_day["existing"].is_object() {
                by_month.push(code);
            } else {
                assert!(
                    next_day["sample"].is_object(),
                    "{code}: a fresh sample for the second transaction"
                );
                assert_eq!(next_day["sample"]["sample"], true, "{code}");
                exact.push(code);
                if numbered {
                    // Saved from the library, it is a new entry, and its
                    // date finds it.
                    let saved = call(
                        "screen_form_save",
                        vec![code.into(), json(next_day["sample"]["draft"].clone())],
                    )
                    .unwrap();
                    assert_eq!(saved["saved"], true, "{code}: {saved}");
                    assert_ne!(saved["id"], first, "{code}: a return of its own");
                    let again = sample_period(TIN, code, typed_parts(code, 2024, 3, 16, 1));
                    assert_eq!(
                        opens_of(code, &again["opens"])["draft"]["id"],
                        saved["id"],
                        "{code}: the second transaction, by its date"
                    );
                    // The same sale saved twice is offered, never entry 3.
                    let twice = call(
                        "screen_form_save",
                        vec![code.into(), json(next_day["sample"]["draft"].clone())],
                    )
                    .unwrap();
                    assert_eq!(twice["saved"], false, "{code}: {twice}");
                    assert!(twice["existing"].is_object(), "{code}");
                }
            }
            let april = sample_period(TIN, code, typed_parts(code, 2024, 4, 15, 1));
            assert!(april["existing"].is_null(), "{code}: April is new");
        }
        exact.sort_unstable();
        by_month.sort_unstable();
        assert_eq!(
            exact,
            ["1606", "1706", "1707", "1800", "1801", "2000OT", "2552"],
            "As needed, keyed by the date (entry-numbered forms by their date too)"
        );
        assert_eq!(
            by_month,
            [
                "1600WP", "2200A", "2200AN", "2200C", "2200M", "2200P", "2200S", "2200T"
            ],
            "Monthly, the day does not matter"
        );
        // The screen index says how often each is filed.
        for code in &exact {
            assert_eq!(schema_entry(code).unwrap()["freq"], "As needed", "{code}");
        }
        for code in &by_month {
            assert_eq!(schema_entry(code).unwrap()["freq"], "Monthly", "{code}");
        }
    }

    /// An entry-numbered return past entry 100 reopens as that entry: its
    /// key is the entry, never read as a transaction's `MMDD` (entry 150 is
    /// not month 1), and entries stop at 255, the last page period.
    #[test]
    fn a_high_entry_number_reopens_as_itself() {
        setup();
        let code = "1706";
        let kind = kind_of(code).unwrap();
        let built = sample_period(TIN, code, typed_parts(code, 2024, 3, 15, 1));
        let mut draft = built["sample"]["draft"].clone();
        draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
        draft["open_ended_key"] = json!(150);
        let saved = save(code, &draft);
        assert_eq!(saved["stored_period"], 150);
        let opens = opens_for(kind, &saved["draft"]).unwrap();
        assert_eq!(opens, json!({ "year": 2024, "period": 150, "key": 150 }));
        let reopened = opens_of(code, &opens);
        assert_eq!(reopened["draft"]["id"], saved["id"]);
        assert_eq!(reopened["period"], 150, "the entry's own number");
        // A transaction's MMDD key still opens on its month.
        let built = sample_period(TIN, "2552", typed_parts("2552", 2024, 3, 15, 1));
        let mut draft = built["sample"]["draft"].clone();
        draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
        let saved = save("2552", &draft);
        let opens = opens_for(kind_of("2552").unwrap(), &saved["draft"]).unwrap();
        assert_eq!(opens, json!({ "year": 2024, "period": 3, "key": 315 }));
        assert_eq!(MAX_ENTRY, u32::from(u8::MAX));
        // An entry past 255 (another writer's) still matches its date: the
        // same sale is never stored again, and the app says why it cannot
        // open it.
        let built = sample_period(TIN, code, typed_parts(code, 2024, 7, 9, 1));
        let mut draft = built["sample"]["draft"].clone();
        let sample = draft.clone();
        draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
        draft["open_ended_key"] = json!(300);
        assert_eq!(save(code, &draft)["stored_period"], 300);
        let refused = call_async(
            "screen_form_sample_period",
            vec![
                TIN.into(),
                code.into(),
                json(typed_parts(code, 2024, 7, 9, 1)),
            ],
        )
        .expect_err("matched, but not openable");
        assert!(
            refused.to_string().contains("entry 300, past entry 255"),
            "{refused}"
        );
        let refused = call("screen_form_save", vec![code.into(), json(sample)])
            .expect_err("never stored twice");
        assert!(refused.to_string().contains("entry 300"), "{refused}");
    }

    /// Decided 2026-10-17: a sample can be saved as a real return. On every
    /// form: the placeholder sample (period not set) is refused with what to
    /// do; one rebuilt for a complete period saves as that period's return,
    /// with what was typed into it; saving it again finds that stored return
    /// (the matching rules: an entry-numbered form by its transaction date)
    /// and saves nothing; an entry-numbered form with no transaction day
    /// takes its next free entry instead, so nothing is replaced either way.
    #[test]
    fn a_library_sample_saves_as_its_periods_return_on_every_form() {
        setup();
        let mut carried = 0;
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let placeholder = sample(code);
            let refused = call(
                "screen_form_save",
                vec![code.into(), json(placeholder["draft"].clone())],
            )
            .expect_err("the period is not set")
            .to_string();
            assert!(refused.contains("period first"), "{code}: {refused}");

            let answer = sample_period(TIN, code, typed_parts(code, 2024, 3, 15, 1));
            assert!(answer["sample"].is_object(), "{code}: {answer}");
            let mut built = answer["sample"]["draft"].clone();
            // The first amount box that takes a typed amount and keeps it
            // through the form's own computation (an off or recomputed box
            // does not), among the first 40: since PR 7 1700's and 1701's
            // first amount boxes are penalties (locked until Edit) or
            // totals the form computes, so the first 12 no longer reach one.
            let def = kind.definition();
            let open_amount = def
                .fillable()
                .filter(|entry| {
                    schema_keys(code).contains(&entry.key)
                        && matches!(
                            def.bindings.get(&entry.key).map(|bound| &bound.binding),
                            Some(Binding::Amount { .. })
                        )
                })
                .take(40)
                .find_map(|entry| {
                    let typed = fill(code, &built, json!({ &entry.key: "1234.00" }));
                    (typed["rejected"].get(&entry.key).is_none()
                        && amount_of(&typed["values"], &entry.key) == 1234.0)
                        .then(|| (entry.key.clone(), typed["draft"].clone()))
                });
            let took = open_amount.is_some();
            let amount = open_amount
                .map(|(key, draft)| {
                    built = draft;
                    key
                })
                .unwrap_or_default();
            assert!(
                built[SAMPLE_MARK]["set"] == true,
                "{code}: rebuilt for its period"
            );
            let saved = call("screen_form_save", vec![code.into(), json(built.clone())])
                .unwrap_or_else(|error| panic!("{code}: {error}"));
            assert_eq!(saved["saved"], true, "{code}: {saved}");
            assert_eq!(saved["status"], "Draft", "{code}");
            assert!(
                saved["draft"].get(SAMPLE_MARK).is_none(),
                "{code}: no longer a sample"
            );
            // Which stored return (2550Q's rows keep no id: its created_at).
            let which = |draft: &Value| {
                if code == "2550Q" {
                    json!(created_at(draft))
                } else {
                    draft["id"].clone()
                }
            };
            let id = which(&saved["draft"]);
            // The page opens it from `opens`, as it opens an offer.
            let stored = opens_of(code, &saved["opens"]);
            assert_eq!(which(&stored["draft"]), id, "{code}: the stored return");
            if took {
                assert_eq!(
                    amount_of(&stored["values"], &amount),
                    1234.0,
                    "{code}: carried"
                );
                carried += 1;
            }
            // Saved again, the same sample never replaces it.
            let again = call("screen_form_save", vec![code.into(), json(built.clone())])
                .unwrap_or_else(|error| panic!("{code}: {error}"));
            // An entry-numbered form with no transaction day (0605,
            // 1707A) cannot match a stored entry: its next entry.
            let dated = sample_period_parts(kind)
                .iter()
                .any(|(_, part)| matches!(part, PeriodPart::Day | PeriodPart::Date));
            if NUMBERED_FORMS.contains(&code) && !dated {
                assert_eq!(again["saved"], true, "{code}: the next entry");
                assert_ne!(which(&again["draft"]), id, "{code}: a return of its own");
                assert_ne!(again["stored_period"], saved["stored_period"], "{code}");
            } else {
                assert_eq!(again["saved"], false, "{code}: {again}");
                assert!(again["existing"].is_object(), "{code}: the offer");
                assert_eq!(
                    which(&opens_of(code, &again["opens"])["draft"]),
                    id,
                    "{code}: the offer opens the stored return"
                );
            }
        }
        assert!(carried >= 35, "{carried} forms carried a typed amount");
    }

    fn amount_of(values: &Value, key: &str) -> f64 {
        agent::parse_amount(values[key].as_str().unwrap_or_default()).unwrap_or(f64::NAN)
    }

    #[test]
    fn a_sample_cannot_be_saved_over_a_stored_return_nor_a_mark_forged() {
        setup();
        let (month, tax) = ("frm1601c:txtMonth", "frm1601c:txtTax14");
        // Attack 1: a sample rebuilt for March 2025 before that return was
        // stored, its mark stripped, saved once the return exists.
        let answer = sample_period(TIN, "1601C", typed_parts("1601C", 2025, 3, 1, 1));
        let typed = fill(
            "1601C",
            &answer["sample"]["draft"],
            json!({ tax: "999.00" }),
        );
        let opened = open_for(TIN, "1601C", 2025, 3);
        let filled = fill("1601C", &opened["draft"], json!({ tax: "1234.00" }));
        let saved = save("1601C", &filled["draft"]);
        let mut stripped = typed["draft"].clone();
        stripped.as_object_mut().unwrap().remove(SAMPLE_MARK);
        let refused = call("screen_form_save", vec!["1601C".into(), json(stripped)])
            .expect_err("an id-less draft never replaces a stored return");
        assert!(refused.to_string().contains("already stored"), "{refused}");
        let stored = open_for(TIN, "1601C", 2025, 3);
        assert_eq!(stored["draft"]["id"], saved["id"]);
        assert_eq!(
            amount(&stored["values"], tax),
            1234.0,
            "the stored return is untouched"
        );
        save("1601C", &stored["draft"]);
        // Attack 2: no mark opens a period: a sample's period is never a fill.
        let mut forged = stored["draft"].clone();
        forged[SAMPLE_MARK] = json!({ "blank": [], "open": [month] });
        let refused = fill("1601C", &forged, json!({ month: "04" }));
        assert!(
            refused["rejected"].get(month).is_some(),
            "{}",
            refused["rejected"]
        );
        let shown = sample("1601C");
        let refused = fill("1601C", &shown["draft"], json!({ month: "04" }));
        assert!(
            refused["rejected"].get(month).is_some(),
            "{}",
            refused["rejected"]
        );
    }

    /// A stored draft's JSON with its status set (top level, or in its lifecycle).
    fn with_status(draft: &Value, status: &str) -> Value {
        let mut draft = draft.clone();
        draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
        if draft["lifecycle"].is_object() {
            draft["lifecycle"]["status"] = json!(status);
        } else {
            draft["status"] = json!(status);
        }
        draft
    }

    #[test]
    fn an_existing_returns_offer_follows_its_status() {
        setup();
        let offer = |code: &str, status: &str| {
            let kind = kind_of(code).unwrap();
            let stored = with_status(&open(code, page_period_of(code).max(1))["draft"], status);
            with_database(|db| existing_return(db, kind, &stored).map_err(HostError::new)).unwrap()
                ["actions"]
                .clone()
        };
        for code in ["0619E", "1601C", "2551Q"] {
            assert_eq!(offer(code, "Draft"), json!(["load", "keep"]), "{code}");
            assert_eq!(offer(code, "Queued"), json!(["view", "keep"]), "{code}");
            assert_eq!(
                offer(code, "Submitted"),
                json!(["view", "amend", "keep"]),
                "{code}"
            );
            assert_eq!(
                offer(code, "Confirmed"),
                json!(["view", "amend", "keep"]),
                "{code}"
            );
            // A Paid return cannot be reverted, so it is never amended here.
            assert_eq!(offer(code, "Paid"), json!(["view", "keep"]), "{code}");
        }
    }

    /// Forms with no "Amended Return?" answer (`QueueableForm::mark_amended`
    /// is false): the host never offers to amend them.
    const FORMS_WITHOUT_AN_AMENDED_ANSWER: &[&str] = &["0605"];

    #[test]
    fn amend_is_offered_only_where_the_form_has_an_amended_answer() {
        setup();
        let mut without = Vec::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let stored = with_status(&open(code, page_period_of(code))["draft"], "Submitted");
            let actions =
                with_database(|db| existing_return(db, kind, &stored).map_err(HostError::new))
                    .unwrap()["actions"]
                    .clone();
            let amend = actions.as_array().unwrap().iter().any(|a| a == "amend");
            match agent::amended_copy(kind, &stored) {
                Ok(copy) => {
                    assert!(amend, "{code}: amendable, so offered");
                    let identity = agent::identity(kind, &copy).unwrap();
                    assert_eq!(identity.status, FilingStatus::Draft, "{code}");
                    assert!(copy["id"].is_null(), "{code}: a new return, no row");
                }
                Err(error) => {
                    assert!(!amend, "{code}: {error}");
                    without.push(code);
                }
            }
        }
        assert_eq!(without, FORMS_WITHOUT_AN_AMENDED_ANSWER, "{without:?}");
    }

    #[test]
    fn the_host_amends_only_a_return_that_reached_bir() {
        setup();
        save("0619E", &open("0619E", 6)["draft"]);
        let refused = call_async(
            "screen_form_amend",
            vec![TIN.into(), "0619E".into(), YEAR.into(), 6.into()],
        )
        .expect_err("a stored Draft is loaded, never amended");
        assert!(
            refused.to_string().contains("submitted or confirmed"),
            "{refused}"
        );
    }

    /// A stored row's status column and data, read raw.
    fn raw_row(id: i64) -> (String, String) {
        with_database(|db| {
            db.conn_for_tests()
                .query_row(
                    "SELECT status, data_json FROM form_drafts WHERE id = ?1",
                    [id],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                )
                .map_err(|e| HostError::new(e.to_string()))
        })
        .unwrap()
    }

    fn raw_count(sql: &str) -> i64 {
        with_database(|db| {
            db.conn_for_tests()
                .query_row(sql, [], |r| r.get::<_, i64>(0))
                .map_err(|e| HostError::new(e.to_string()))
        })
        .unwrap()
    }

    fn raw_exec(sql: &str, args: &[&str]) {
        with_database(|db| {
            let mut sql = sql.to_string();
            for (i, arg) in args.iter().enumerate() {
                sql = sql.replace(
                    &format!("?{}", i + 1),
                    &format!("'{}'", arg.replace('\'', "''")),
                );
            }
            db.conn_for_tests()
                .execute_batch(&sql)
                .map_err(|e| HostError::new(e.to_string()))
        })
        .unwrap()
    }

    /// Save `draft` (no marks) and turn its row into a return that reached BIR.
    fn store_filed(code: &str, draft: &Value, status: &str) -> i64 {
        let mut draft = draft.clone();
        draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
        let id = save(code, &draft)["id"].as_i64().unwrap();
        let (_, raw) = raw_row(id);
        let mut filed = with_status(&serde_json::from_str(&raw).unwrap(), status);
        if filed["lifecycle"].is_object() {
            filed["lifecycle"]["submitted_at"] = json!("2024-04-10T01:02:03+00:00");
        } else {
            filed["submitted_at"] = json!("2024-04-10T01:02:03+00:00");
        }
        raw_exec(
            &format!("UPDATE form_drafts SET status = ?1, data_json = ?2 WHERE id = {id}"),
            &[status, &serde_json::to_string(&filed).unwrap()],
        );
        id
    }

    fn opens_of(code: &str, opens: &Value) -> Value {
        call_async(
            "screen_form_open",
            vec![
                TIN.into(),
                code.into(),
                json(opens["year"].clone()),
                json(opens["period"].clone()),
                json(opens["key"].clone()),
                json(opens["new_key"].clone()),
                json(opens["new_key_from"].clone()),
            ],
        )
        .unwrap_or_else(|error| panic!("{code} opens {opens}: {error}"))
    }

    #[test]
    fn an_exact_key_that_is_no_longer_stored_fails() {
        setup();
        // Nothing is stored for 2031: the open and the amend by key fail and
        // never fall back to a period scan or a new return.
        for (code, period, key) in [
            ("0619E", 3, 3),
            ("2551Q", 2, 2),
            ("1601C", 4, 4),
            ("2550Q", 1, 1),
            ("1606", 3, 315),
        ] {
            for function in ["screen_form_open", "screen_form_amend"] {
                let error = call_async(
                    function,
                    vec![
                        TIN.into(),
                        code.into(),
                        2031_i64.into(),
                        i64::from(period).into(),
                        i64::from(key).into(),
                    ],
                )
                .expect_err(&format!("{code} {function} by a missing key"));
                assert!(
                    error
                        .to_string()
                        .contains("That return is no longer stored"),
                    "{code} {function}: {error}"
                );
            }
            // Without a key the period opens (a new return).
            call_async(
                "screen_form_open",
                vec![
                    TIN.into(),
                    code.into(),
                    2031_i64.into(),
                    i64::from(period).into(),
                ],
            )
            .unwrap_or_else(|error| panic!("{code}: {error}"));
        }
    }

    #[test]
    fn a_rebuilt_sample_is_exactly_the_typed_period_on_every_form() {
        setup();
        let mut failures = Vec::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let parts = sample_period_parts(kind);
            let typed = typed_parts(code, 2024, 3, 15, 1);
            let answer = sample_period(TIN, code, typed.clone());
            let rebuilt = &answer["sample"];
            // Every period part shows what was typed.
            for (key, part) in &parts {
                let want = typed[key].as_str().unwrap();
                let shown = rebuilt["values"][key].as_str().unwrap_or("");
                let ok = match part {
                    PeriodPart::Quarter(_) => (shown == "true") == (want == "true"),
                    PeriodPart::Year => {
                        shown == want || (shown.len() == 2 && want.ends_with(shown))
                    }
                    _ => shown.trim_start_matches('0') == want.trim_start_matches('0'),
                };
                if !ok {
                    failures.push(format!(
                        "{code}: {key} ({}) = `{shown}`, typed `{want}`",
                        part.name()
                    ));
                }
            }
            // And the draft is the return for that period (an independent
            // check: its identity, not the field map).
            let mut draft = rebuilt["draft"].clone();
            draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
            let identity = agent::identity(kind, &draft).unwrap();
            if identity.taxable_year != 2024 {
                failures.push(format!("{code}: year {}", identity.taxable_year));
            }
            let period_ok = match identity.period {
                FilingPeriod::Monthly(month) => month == 3,
                FilingPeriod::Quarterly(quarter) => quarter == 1,
                FilingPeriod::Annual => true,
                FilingPeriod::OpenEnded(key) => {
                    key == 315 || NUMBERED_FORMS.contains(&code) || (code == "2553" && key == 1)
                }
            };
            if !period_ok {
                failures.push(format!("{code}: period {:?}", identity.period));
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn a_year_counts_only_with_all_its_digits() {
        setup();
        // A four-digit year is the year typed: "0020" and "0099" are out of
        // range, never 2020 or 2099.
        for year in ["2", "20", "202", "20x4", "0020", "0099", "0024"] {
            let answer = sample_period(
                TIN,
                "2551Q",
                json!({"frm2551Qv2018:txtYear": year, "frm2551Qv2018:qtr_4": "true"}),
            );
            assert_eq!(answer, json!({"complete": false}), "{year}");
        }
        let answer = sample_period(
            TIN,
            "2551Q",
            json!({"frm2551Qv2018:txtYear": "2024", "frm2551Qv2018:qtr_4": "true"}),
        );
        assert_eq!(answer["complete"], true);
    }

    #[test]
    fn every_existing_answer_opens_the_matched_return() {
        setup();
        let mut failures = Vec::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            if NUMBERED_FORMS.contains(&code) {
                continue;
            }
            let typed = typed_parts(code, 2024, 3, 15, 1);
            let built = sample_period(TIN, code, typed.clone());
            let mut draft = built["sample"]["draft"].clone();
            draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
            let saved = match call("screen_form_save", vec![code.into(), json(draft)]) {
                Ok(saved) => saved,
                Err(error) => {
                    failures.push(format!("{code}: the rebuilt sample does not save: {error}"));
                    continue;
                }
            };
            let answer = sample_period(TIN, code, typed);
            if !answer["existing"].is_object() {
                failures.push(format!("{code}: no existing answer: {answer}"));
                continue;
            }
            let opened = opens_of(code, &answer["opens"]);
            let id = opened["draft"]["id"].clone();
            if !id.is_null() && id != saved["id"] {
                failures.push(format!("{code}: opened row {id}, stored {}", saved["id"]));
            }
            let mut d = opened["draft"].clone();
            d.as_object_mut().unwrap().remove(SAMPLE_MARK);
            let identity = agent::identity(kind, &d).unwrap();
            if identity.taxable_year != 2024 {
                failures.push(format!("{code}: opened {:?}", identity));
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn two_returns_in_one_year_each_open_as_themselves() {
        setup();
        for (code, first, second) in [
            (
                "2553",
                typed_parts("2553", 2024, 3, 15, 1),
                typed_parts("2553", 2024, 9, 15, 3),
            ),
            (
                "2552",
                typed_parts("2552", 2024, 3, 15, 1),
                typed_parts("2552", 2024, 9, 20, 3),
            ),
            (
                "2000OT",
                typed_parts("2000OT", 2024, 3, 15, 1),
                typed_parts("2000OT", 2024, 9, 20, 3),
            ),
        ] {
            let mut ids = Vec::new();
            for typed in [&first, &second] {
                let built = sample_period(TIN, code, typed.clone());
                let mut draft = built["sample"]["draft"].clone();
                draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
                ids.push(save(code, &draft)["id"].clone());
            }
            assert_ne!(ids[0], ids[1], "{code}: two returns");
            for (typed, id) in [(&first, &ids[0]), (&second, &ids[1])] {
                let answer = sample_period(TIN, code, typed.clone());
                assert!(answer["existing"].is_object(), "{code}: {answer}");
                assert_eq!(
                    opens_of(code, &answer["opens"])["draft"]["id"],
                    *id,
                    "{code}"
                );
            }
        }
    }

    #[test]
    fn an_entry_numbered_form_starts_with_new_return() {
        setup();
        for code in NUMBERED_FORMS {
            save(code, &open_for(TIN, code, 2024, 3)["draft"]);
            let answer = sample_period(TIN, code, typed_parts(code, 2024, 3, 15, 1));
            assert_eq!(answer["complete"], true, "{code}: {answer}");
            assert!(
                answer["existing"].is_null(),
                "{code}: an entry number never matches a date"
            );
            assert!(
                answer["opens"].is_null(),
                "{code}: Start a return opens New return"
            );
        }
    }

    #[test]
    fn a_0605_quarter_is_its_quarter() {
        setup();
        let answer = sample_period(TIN, "0605", typed_parts("0605", 2024, 3, 15, 3));
        let rebuilt = &answer["sample"];
        assert_eq!(
            rebuilt["draft"]["quarter"], 3,
            "the typed quarter, not an entry number"
        );
        assert_eq!(rebuilt["values"]["itemQuarter_3"], "true");
        let mut draft = rebuilt["draft"].clone();
        draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
        let identity = agent::identity(kind_of("0605").unwrap(), &draft).unwrap();
        assert_eq!(identity.period, FilingPeriod::OpenEnded(1), "entry 1");
    }

    #[test]
    fn a_donation_or_death_date_is_its_returns_period() {
        // 1800's date of donation and 1801's date of death are those
        // returns' periods. They are bound by their own month, day and year
        // fields, not as parts of one date field, so the refund-date rule
        // (a part of a date other than /transaction_date) never applies.
        for (code, expected) in [
            (
                "1800",
                [
                    "frm1800v2018:txtMonth=month",
                    "frm1800v2018:txtDate=day",
                    "frm1800v2018:txtYear=year",
                ],
            ),
            (
                "1801",
                [
                    "frm1801v2018:txtDateMonth=month",
                    "frm1801v2018:txtDateDay=day",
                    "frm1801v2018:txtDateYear=year",
                ],
            ),
        ] {
            let parts: Vec<String> = sample_period_parts(kind_of(code).unwrap())
                .into_iter()
                .map(|(key, part)| format!("{key}={}", part.name()))
                .collect();
            assert_eq!(parts, expected, "{code}");
        }
    }

    #[test]
    fn a_refund_date_and_a_computed_day_are_not_period_parts() {
        setup();
        let parts: Vec<String> = sample_period_parts(kind_of("1604C").unwrap())
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        assert_eq!(
            parts,
            ["frm1604c:txtYear"],
            "1604C's refund date is an answer"
        );
        let parts: Vec<String> = sample_period_parts(kind_of("1707A").unwrap())
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        assert!(
            !parts.iter().any(|key| key.ends_with("txtI1YearEndDay")),
            "1707A's year-end day is computed: {parts:?}"
        );
    }

    #[test]
    fn a_future_typed_year_is_judged_and_a_placeholder_holds_its_messages() {
        setup();
        // 2099 typed into a sample is the period the filer chose: judged.
        let answer = sample_period(TIN, "2200M", typed_parts("2200M", 2099, 3, 15, 1));
        let errors = answer["sample"]["errors"].to_string().to_ascii_lowercase();
        assert!(errors.contains("future"), "{errors}");
        // The placeholder's own year is held: the same validation names held
        // boxes, and the sample shows none of those messages.
        let opened = sample("1701MS");
        let blank = strings(&opened["blank"]);
        let mut draft = opened["draft"].clone();
        draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
        let validated =
            call_async("screen_form_validate", vec!["1701MS".into(), json(draft)]).unwrap();
        let held: Vec<&Value> = validated["errors"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| strings(&e["keys"]).iter().any(|k| blank.contains(k)))
            .collect();
        assert!(!held.is_empty(), "the placeholder's own messages exist");
        for error in held {
            assert!(
                !opened["errors"].as_array().unwrap().contains(error),
                "held: {error}"
            );
        }
    }

    #[test]
    fn direct_radio_steps_keep_a_returns_period() {
        setup();
        let opened = open("2550Q", 1);
        let key = "frm2550qv2024:OptQuarter1";
        let refused = fill("2550Q", &opened["draft"], json!({ key: "false" }));
        assert!(
            refused["rejected"].get(key).is_some(),
            "{}",
            refused["rejected"]
        );
        let mut draft = refused["draft"].clone();
        draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
        let identity = agent::identity(AgentFormKind::from_code("2550Q").unwrap(), &draft).unwrap();
        assert_eq!(identity.period, FilingPeriod::Quarterly(1));
    }

    #[test]
    fn a_draft_saves_only_to_its_own_row() {
        setup();
        let march = save("1601C", &open_for(TIN, "1601C", 2024, 3)["draft"]);
        let april = save("1601C", &open_for(TIN, "1601C", 2024, 4)["draft"]);
        let mut wrong = open_for(TIN, "1601C", 2024, 4)["draft"].clone();
        wrong["id"] = march["id"].clone();
        let refused = call("screen_form_save", vec!["1601C".into(), json(wrong)])
            .expect_err("an id from another row");
        assert!(refused.to_string().contains("row"), "{refused}");
        let mut ghost = open_for(TIN, "1601C", 2024, 5)["draft"].clone();
        ghost["id"] = json!(99999);
        let refused = call("screen_form_save", vec!["1601C".into(), json(ghost)])
            .expect_err("an id with no row");
        assert!(refused.to_string().contains("not stored"), "{refused}");
        let _ = april;
    }

    /// `value` with every number as f64: the host's JSON bridge writes 0 for
    /// a stored 0.0.
    fn numbers_as_f64(value: &Value) -> Value {
        match value {
            Value::Number(number) => json!(number.as_f64()),
            Value::Array(list) => Value::Array(list.iter().map(numbers_as_f64).collect()),
            Value::Object(object) => Value::Object(
                object
                    .iter()
                    .map(|(k, v)| (k.clone(), numbers_as_f64(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// The first fillable amount box on screen, for tagging an amendment.
    fn first_amount_box(code: &str) -> String {
        let def = kind_of(code).unwrap().definition();
        def.fillable()
            .find(|entry| {
                schema_keys(code).contains(&entry.key)
                    && matches!(
                        def.bindings.get(&entry.key).map(|bound| &bound.binding),
                        Some(Binding::Amount { .. })
                    )
            })
            .map(|entry| entry.key.clone())
            .expect("an amount box")
    }

    /// The page's save never stores a dry-run fact a client put in the draft,
    /// at the top level or inside `lifecycle`.
    #[test]
    fn a_page_save_never_stores_a_clients_dry_run_fact() {
        setup();
        for (code, period) in [("0619E", 6i64), ("1601C", 6), ("2551Q", 2)] {
            let opened = open_for(TIN, code, 2024, period);
            let mut draft = opened["draft"].clone();
            draft.as_object_mut().unwrap().remove(SAMPLE_MARK);
            draft["submitted_dry_run"] = json!(true);
            draft["submitted_via_relay"] = json!(true);
            if draft["lifecycle"].is_object() {
                draft["lifecycle"]["submitted_dry_run"] = json!(true);
                draft["lifecycle"]["submitted_via_relay"] = json!(true);
            }
            let id = save(code, &draft)["id"].as_i64().unwrap();
            assert!(!raw_row(id).1.contains("submitted_dry_run"), "{code}");
            assert!(!raw_row(id).1.contains("submitted_via_relay"), "{code}");
            assert_eq!(
                open_for(TIN, code, 2024, period)["submitted_dry_run"],
                false,
                "{code}"
            );
        }
    }

    #[test]
    fn open_says_whether_the_send_was_a_dry_run() {
        setup();
        for (code, period) in [("0619E", 6i64), ("1601C", 6), ("2551Q", 2)] {
            let opened = open_for(TIN, code, 2024, period);
            let id = store_filed(code, &opened["draft"], "Submitted");
            // A real send (and every return sent before the fact was kept).
            let real = open_for(TIN, code, 2024, period);
            assert!(real["submitted_at"].is_string(), "{code}");
            assert_eq!(real["submitted_dry_run"], false, "{code}");
            assert!(!raw_row(id).1.contains("submitted_dry_run"), "{code}");
            // The sample's offer of the stored return says it too.
            let offered = || {
                sample_period(
                    TIN,
                    code,
                    typed_parts(code, 2024, period as u8, 1, period as u8),
                )["existing"]["submitted_dry_run"]
                    .clone()
            };
            assert_eq!(offered(), false, "{code}");
            // A real send of a form with an amended-return answer offers Amend.
            let amend_offered = || {
                sample_period(
                    TIN,
                    code,
                    typed_parts(code, 2024, period as u8, 1, period as u8),
                )["existing"]["actions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|action| action == "amend")
            };
            assert!(amend_offered(), "{code}: a real send can be amended");

            // The worker's dry-run send, as bir-core stores it.
            let (_, raw) = raw_row(id);
            let mut sent: Value = serde_json::from_str(&raw).unwrap();
            if sent["lifecycle"].is_object() {
                sent["lifecycle"]["submitted_dry_run"] = json!(true);
            } else {
                sent["submitted_dry_run"] = json!(true);
            }
            raw_exec(
                &format!("UPDATE form_drafts SET data_json = ?1 WHERE id = {id}"),
                &[&serde_json::to_string(&sent).unwrap()],
            );
            let dry = open_for(TIN, code, 2024, period);
            assert_eq!(dry["status"], "Submitted", "{code}");
            assert_eq!(dry["submitted_at"], real["submitted_at"], "{code}");
            assert_eq!(dry["submitted_dry_run"], true, "{code}");
            assert_eq!(offered(), true, "{code}");
            // A dry run reached nobody: there is nothing to amend.
            assert!(!amend_offered(), "{code}: a dry run is not amended");
        }
    }

    /// Link 3 of 3 of "a relay dry_run result never reads as filed" (link 1:
    /// bir-submit `client::tests::a_relay_dry_run_result_with_its_signed_receipt_is_a_verified_test_send`;
    /// link 2: bir-core `background_cron::tests::a_relay_dry_run_result_is_stored_as_a_test_send_on_every_path`).
    /// The shared fixture's result through bir-core's `send_outcome`, stored
    /// as link 2 proves the worker stores it (Submitted, `submitted_dry_run`,
    /// the receipt, not the mock relay), for each storage shape: the open,
    /// the returns list and the deadline rows all say a test send, never a
    /// send that reached the BIR, and the deadline stays open (its row says
    /// `submitted_dry_run`, which the screens read as not filed).
    #[test]
    fn a_relay_dry_run_result_never_reads_as_filed() {
        use crate::send_state::TEST_SENT_LINE;
        let report = bir_core::relay::dry_run_result_fixture_report();
        let codes = [("1601C", 6i64), ("2551Q", 2), ("0619E", 5)];
        setup_taxpayer_filing(&codes.map(|(code, _)| code));
        for (code, period) in codes {
            let opened = open_for(TIN, code, 2026, period);
            let id = store_filed(code, &opened["draft"], "Submitted");
            let (_, raw) = raw_row(id);
            let mut sent: Value = serde_json::from_str(&raw).unwrap();
            let lifecycle = if sent["lifecycle"].is_object() {
                &mut sent["lifecycle"]
            } else {
                &mut sent
            };
            lifecycle["submitted_dry_run"] = json!(report.simulated);
            lifecycle["submitted_via_relay"] = json!(false);
            lifecycle["relay_receipt"] = json!(report.relay_receipt);
            raw_exec(
                &format!("UPDATE form_drafts SET data_json = ?1 WHERE id = {id}"),
                &[&serde_json::to_string(&sent).unwrap()],
            );

            let open = open_for(TIN, code, 2026, period);
            assert_eq!(open["status"], "Submitted", "{code}: the stored status");
            assert_eq!(open["submitted_dry_run"], true, "{code}");
            assert_eq!(open["send"]["stage"], "test_sent", "{code}");
            assert_eq!(open["send"]["line"], TEST_SENT_LINE, "{code}");

            let (_, _, print_test_send) =
                with_database(|db| print_map(db, kind_of(code).unwrap(), &sent)).unwrap();
            assert!(
                print_test_send,
                "{code}: the print path knows it is a test send"
            );

            let rows = call("list_returns", vec!["all".into()]).unwrap();
            let row = rows
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["id"] == id)
                .unwrap_or_else(|| panic!("{code}: listed"))
                .clone();
            assert_eq!(row["send"]["stage"], "test_sent", "{code}");
            assert_eq!(row["send"]["line"], TEST_SENT_LINE, "{code}");
            assert_eq!(row["submitted_via_relay"], false, "{code}");

            let due = call(
                "deadlines_between",
                vec!["2026-01-01".into(), "2026-12-31".into()],
            )
            .unwrap();
            let due = due
                .as_array()
                .unwrap()
                .iter()
                .find(|due| due["draft_id"] == id)
                .unwrap_or_else(|| panic!("{code}: a deadline row"))
                .clone();
            assert_eq!(
                due["submitted_dry_run"], true,
                "{code}: the deadline stays open"
            );

            for send in [&open["send"], &row["send"]] {
                assert_ne!(send["stage"], "sent", "{code}");
                assert_eq!(send["line"], TEST_SENT_LINE, "{code}");
            }
        }
    }

    /// The document the real `open_print_preview` path just wrote, captured under `cfg(test)` before the transient
    /// source file is removed. The test never re-derives the print pipeline.
    fn captured_preview_html() -> String {
        crate::bir_module::take_print_preview_captures()
            .pop()
            .expect("screen_form_print wrote a print-preview document")
    }

    /// The window key is the saved draft's id, never the form-and-period or taxpayer identity: two
    /// periods of one form cannot overwrite each other and no TIN-shaped value reaches the host map.
    #[test]
    fn a_print_preview_window_is_keyed_by_the_draft_id() {
        setup_taxpayer_filing(&["1601C"]);
        let fresh = open_for(TIN, "1601C", 2026, 6);
        let saved = save("1601C", &fresh["draft"]);
        let id = saved["id"].as_i64().expect("saved draft id");
        let open = open_for(TIN, "1601C", 2026, 6);
        assert_eq!(open["draft"]["id"], saved["id"]);
        call(
            "screen_form_print",
            vec!["1601C".into(), json(open["draft"].clone())],
        )
        .unwrap();
        assert!(
            crate::hooks::hooks().print_preview_has_live(&format!("draft-{id}")),
            "the live preview key is the draft id"
        );
        assert!(
            !crate::hooks::hooks().print_preview_has_live("1601C"),
            "the form code alone is not the key"
        );
        assert!(
            !crate::hooks::hooks().print_preview_has_live(TIN),
            "the TIN is never the key"
        );
    }

    #[test]
    fn a_test_send_print_preview_is_marked_from_the_opened_fact() {
        setup_taxpayer_filing(&["1601C"]);
        let opened = open_for(TIN, "1601C", 2026, 6);
        let id = store_filed("1601C", &opened["draft"], "Submitted");
        let (_, raw) = raw_row(id);
        let mut sent: Value = serde_json::from_str(&raw).unwrap();
        sent["submitted_dry_run"] = json!(true);
        raw_exec(
            &format!("UPDATE form_drafts SET data_json = ?1 WHERE id = {id}"),
            &[&serde_json::to_string(&sent).unwrap()],
        );

        let open = open_for(TIN, "1601C", 2026, 6);
        let printed = call(
            "screen_form_print",
            vec!["1601C".into(), json(open["draft"].clone())],
        )
        .unwrap();
        assert!(
            !std::path::PathBuf::from(printed["path"].as_str().unwrap()).exists(),
            "the preview source is deleted once read"
        );
        let html = captured_preview_html();
        assert!(
            html.contains("Test send: not filed. Nothing reached the BIR."),
            "the preview itself says the test send is not filed"
        );
    }

    /// A real Submitted return is exactly a filed print: no test-send warning and the unchanged paper CSS.
    #[test]
    fn a_real_submitted_filing_prints_without_the_test_send_warning() {
        setup_taxpayer_filing(&["1601C"]);
        let opened = open_for(TIN, "1601C", 2026, 6);
        store_filed("1601C", &opened["draft"], "Submitted");
        let open = open_for(TIN, "1601C", 2026, 6);
        assert_eq!(open["draft"]["status"], "Submitted");
        assert_ne!(open["draft"]["submitted_dry_run"], true);

        call(
            "screen_form_print",
            vec!["1601C".into(), json(open["draft"].clone())],
        )
        .unwrap();
        let html = captured_preview_html();
        assert!(!html.contains("Test send: not filed"));
        assert!(!html.contains("test-send-warning"));
        assert!(html.contains("body>:not(.sheet){display:none !important}"));
        assert!(!html.contains("body>:not(.sheet):not"));
    }

    /// A test send later Confirmed is a real filing on paper: the status decides together with the mark, so the
    /// warning goes away and the receipt page stays. Dev Mode's confirmation intentionally reaches this state.
    #[test]
    fn a_confirmed_return_with_the_test_send_mark_prints_as_filed_with_its_receipt() {
        setup_taxpayer_filing(&["1601C"]);
        let opened = open_for(TIN, "1601C", 2026, 6);
        let id = store_filed("1601C", &opened["draft"], "Submitted");
        let (_, raw) = raw_row(id);
        let mut sent: Value = serde_json::from_str(&raw).unwrap();
        sent["submitted_dry_run"] = json!(true);
        sent["submission_filename"] = json!("12345678800000-1601Cv2018-062026.xml");
        raw_exec(
            &format!("UPDATE form_drafts SET data_json = ?1 WHERE id = {id}"),
            &[&serde_json::to_string(&sent).unwrap()],
        );

        let outcome = with_database(|db| {
            bir_core::dev_mode::simulate_bir_confirmation(
                db,
                "12345678800000-1601Cv2018-062026.xml",
            )
            .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        assert_eq!(outcome, bir_core::db::ReceiptConfirmationOutcome::Confirmed);

        let (_, confirmed_raw) = raw_row(id);
        let confirmed: Value = serde_json::from_str(&confirmed_raw).unwrap();
        assert_eq!(confirmed["status"], "Confirmed");
        assert_eq!(
            confirmed["submitted_dry_run"], true,
            "the historical mark is not rewritten"
        );
        let (_, receipt, test_send) =
            with_database(|db| print_map(db, kind_of("1601C").unwrap(), &confirmed)).unwrap();
        assert!(
            !test_send,
            "Confirmed plus the old mark is not a test-send print"
        );
        assert!(receipt.is_some(), "the proof of filing stays on the print");

        call(
            "screen_form_print",
            vec!["1601C".into(), json(confirmed.clone())],
        )
        .unwrap();
        let html = captured_preview_html();
        assert!(!html.contains("Test send: not filed"));
        assert!(
            html.contains("page-receipt"),
            "the printed filing keeps its receipt page"
        );
    }

    /// A live preview does not look the row up again: the fact read when the page opened is enough, and a row
    /// that cannot be read again never stops that opened draft from printing.
    #[test]
    fn a_return_whose_row_cannot_be_read_again_still_prints_from_the_opened_facts() {
        setup_taxpayer_filing(&["1601C"]);
        let opened = open_for(TIN, "1601C", 2026, 6);
        let id = store_filed("1601C", &opened["draft"], "Submitted");
        let (_, raw) = raw_row(id);
        let mut sent: Value = serde_json::from_str(&raw).unwrap();
        sent["submitted_dry_run"] = json!(true);
        raw_exec(
            &format!("UPDATE form_drafts SET data_json = ?1 WHERE id = {id}"),
            &[&serde_json::to_string(&sent).unwrap()],
        );
        let open = open_for(TIN, "1601C", 2026, 6);
        assert_eq!(open["draft"]["submitted_dry_run"], true);
        raw_exec(&format!("DELETE FROM form_drafts WHERE id = {id}"), &[]);

        call(
            "screen_form_print",
            vec!["1601C".into(), json(open["draft"].clone())],
        )
        .unwrap();
        let html = captured_preview_html();
        assert!(html.contains("Test send: not filed. Nothing reached the BIR."));
    }

    /// The generic lifecycle shape (`lifecycle.submitted_dry_run`) reaches the same print decision through the
    /// page's print call, not only through the typed helper.
    #[test]
    fn a_generic_lifecycle_test_send_print_carries_the_warning() {
        setup_taxpayer_filing(&["0619E"]);
        let opened = open_for(TIN, "0619E", 2026, 5);
        let mut sent = opened["draft"].clone();
        sent["status"] = json!("Submitted");
        let mut lifecycle = serde_json::Map::new();
        for key in [
            "status",
            "created_at",
            "updated_at",
            "queued_at",
            "submitted_at",
            "submission_attempts",
            "submission_error",
            "next_retry_at",
            "submitted_dry_run",
            "submitted_via_relay",
            "receipt_id",
        ] {
            if let Some(value) = sent.as_object_mut().unwrap().remove(key) {
                lifecycle.insert(key.to_string(), value);
            }
        }
        lifecycle.insert("submitted_dry_run".to_string(), json!(true));
        sent["lifecycle"] = Value::Object(lifecycle);
        assert!(
            sent["lifecycle"].is_object(),
            "the synthetic draft has the generic lifecycle shape"
        );
        assert_eq!(sent["lifecycle"]["submitted_dry_run"], true);
        call(
            "screen_form_print",
            vec!["0619E".into(), json(sent.clone())],
        )
        .unwrap();
        let html = captured_preview_html();
        assert!(html.contains("Test send: not filed. Nothing reached the BIR."));
    }

    #[test]
    fn a_filed_original_does_not_take_the_current_amendments_test_send_fact() {
        setup_taxpayer_filing(&["1601C"]);
        let opened = open_for(TIN, "1601C", 2026, 6);
        let id = store_filed("1601C", &opened["draft"], "Submitted");
        let (_, original_raw) = raw_row(id);
        let original: Value = serde_json::from_str(&original_raw).unwrap();
        let mut current = original.clone();
        current["submitted_dry_run"] = json!(true);
        current["updated_at"] = json!("2030-01-01T00:00:00Z");
        raw_exec(
            &format!("UPDATE form_drafts SET data_json = ?1 WHERE id = {id}"),
            &[&serde_json::to_string(&current).unwrap()],
        );

        // Able to fail end to end: printing the original as its page holds it (the open fact
        // false) carries no warning though the CURRENT row for the period is a test send; printing
        // the current amendment (fact true) carries it. A print path that re-keyed the fact by
        // period would warn on both.
        let print_original = print_draft_with_opened_dry_run(&original, false);
        assert_ne!(
            print_original["submitted_dry_run"], true,
            "a historical original keeps its own send facts"
        );
        call(
            "screen_form_print",
            vec!["1601C".into(), json(original.clone())],
        )
        .unwrap();
        let html = captured_preview_html();
        assert!(
            !html.contains("Test send: not filed"),
            "the original prints as the real filing it is"
        );
        call(
            "screen_form_print",
            vec!["1601C".into(), json(current.clone())],
        )
        .unwrap();
        let html = captured_preview_html();
        assert!(
            html.contains("Test send: not filed"),
            "the test-sent amendment warns on every page"
        );
    }

    /// `send` in the open's answer is the stored return's send state
    /// (send_state.rs), for each storage shape: null on a plain Draft and a
    /// Submitted return without a relay receipt, `refused` on a Draft the
    /// worker put back with the server's sentence, `held` and
    /// `needs_attention` on Queued ones, `sent` with a receipt.
    #[test]
    fn open_says_what_the_send_is() {
        setup();
        for (code, period) in [("0619E", 5i64), ("1601C", 5), ("2551Q", 3)] {
            let reason_key = if code == "2551Q" {
                "last_error"
            } else {
                "submission_error"
            };
            let opened = open_for(TIN, code, 2024, period);
            assert!(opened["send"].is_null(), "{code}: a new return");
            let id = store_filed(code, &opened["draft"], "Submitted");
            assert!(
                open_for(TIN, code, 2024, period)["send"].is_null(),
                "{code}: sent without a receipt"
            );
            let restore = |status: &str, set: &[(&str, Value)]| {
                let (_, raw) = raw_row(id);
                let mut stored = with_status(&serde_json::from_str(&raw).unwrap(), status);
                let at = if stored["lifecycle"].is_object() {
                    &mut stored["lifecycle"]
                } else {
                    &mut stored
                };
                for (key, value) in set {
                    at[*key] = value.clone();
                }
                raw_exec(
                    &format!("UPDATE form_drafts SET status = ?1, data_json = ?2 WHERE id = {id}"),
                    &[status, &serde_json::to_string(&stored).unwrap()],
                );
                open_for(TIN, code, 2024, period)["send"].clone()
            };
            let sent = restore("Submitted", &[("relay_receipt", json!("a.b.c"))]);
            assert_eq!(sent["stage"], "sent", "{code}: {sent}");
            let held = restore(
                "Queued",
                &[
                    ("relay_receipt", Value::Null),
                    ("submitted_at", Value::Null),
                    (reason_key, json!("Buwiz is holding sends for now.")),
                    ("next_retry_at", json!("2026-11-24T07:40:00+00:00")),
                ],
            );
            assert_eq!(held["stage"], "held", "{code}: {held}");
            assert_eq!(held["line"], "Buwiz is holding sends for now.", "{code}");
            assert_eq!(held["next_try_at"], "2026-11-24T07:40:00+00:00", "{code}");
            let unknown = restore(
                "Queued",
                &[
                    ("submission_claim_token", json!("token")),
                    ("submission_claimed_at", json!("2026-11-24T07:00:00+00:00")),
                    (
                        "submission_put_started_at",
                        json!("2026-11-24T07:00:01+00:00"),
                    ),
                ],
            );
            assert_eq!(unknown["stage"], "needs_attention", "{code}: {unknown}");
            assert_eq!(unknown["can_resolve"], true, "{code}");
            let refused = restore(
                "Draft",
                &[
                    ("submission_claim_token", Value::Null),
                    ("submission_claimed_at", Value::Null),
                    ("submission_put_started_at", Value::Null),
                    ("next_retry_at", Value::Null),
                    (reason_key, json!("Not on your account. (tin_not_active)")),
                ],
            );
            assert_eq!(refused["stage"], "refused", "{code}: {refused}");
            assert_eq!(refused["line"], "Not on your account.", "{code}");
            assert_eq!(refused["code"], "tin_not_active", "{code}");
        }
    }

    /// Whether a return went to the mock relay is the stored fact of its send, not how this run sends.
    #[test]
    fn open_says_whether_the_send_went_to_the_mock_relay() {
        setup();
        for (code, period) in [("0619E", 6i64), ("1601C", 6), ("2551Q", 2)] {
            let opened = open_for(TIN, code, 2024, period);
            let id = store_filed(code, &opened["draft"], "Submitted");
            assert_eq!(
                open_for(TIN, code, 2024, period)["submitted_via_relay"],
                false,
                "{code}"
            );
            let (_, raw) = raw_row(id);
            let mut sent: Value = serde_json::from_str(&raw).unwrap();
            if sent["lifecycle"].is_object() {
                sent["lifecycle"]["submitted_via_relay"] = json!(true);
            } else {
                sent["submitted_via_relay"] = json!(true);
            }
            raw_exec(
                &format!("UPDATE form_drafts SET data_json = ?1 WHERE id = {id}"),
                &[&serde_json::to_string(&sent).unwrap()],
            );
            let relayed = open_for(TIN, code, 2024, period);
            assert_eq!(relayed["submitted_via_relay"], true, "{code}");
            assert_eq!(relayed["submitted_dry_run"], false, "{code}");
        }
    }

    #[test]
    fn an_amendments_first_save_is_one_transaction_and_keeps_the_filed_original() {
        setup();
        for (code, period) in [
            ("0619E", 6i64),
            ("1601C", 6),
            ("2551Q", 2),
            ("2550Q", 2),
            ("1701Q", 2),
            ("2200AN", 6),
        ] {
            let opened = open_for(TIN, code, 2024, period);
            let id = store_filed(code, &opened["draft"], "Submitted");
            let original = raw_row(id);
            let filed = open_for(TIN, code, 2024, period);
            let key = stored_period(kind_of(code).unwrap(), &{
                let mut d = filed["draft"].clone();
                d.as_object_mut().unwrap().remove(SAMPLE_MARK);
                d
            });
            let amend = |key: Option<i64>| {
                call_async(
                    "screen_form_amend",
                    vec![
                        TIN.into(),
                        code.into(),
                        2024i64.into(),
                        period.into(),
                        json(json!(key)),
                    ],
                )
                .unwrap_or_else(|error| panic!("{code} amends: {error}"))
            };
            let amended = amend(key);
            assert_eq!(
                amended["draft"][AMENDMENT_MARK]["status"], "Submitted",
                "{code}"
            );
            assert_eq!(raw_row(id), original, "{code}: nothing stored by amending");
            let tag = first_amount_box(code);
            let mut edits = Map::new();
            if code == "0619E" {
                edits.insert("frm0619E:optWithheld:Y".into(), json!("true"));
            }
            edits.insert(tag.clone(), json!("4242.42"));
            let typed = fill(code, &amended["draft"], Value::Object(edits));
            let snapshots = || raw_count("SELECT COUNT(*) FROM amendment_snapshots");
            let before = snapshots();

            // D1: the amendment's own write (a Draft row written as a Draft,
            // after the revert in the same transaction) fails: nothing changes.
            raw_exec(
                "CREATE TRIGGER block_amendment BEFORE UPDATE ON form_drafts WHEN OLD.status = 'Draft' AND NEW.status = 'Draft' BEGIN SELECT RAISE(ABORT, 'blocked'); END;",
                &[],
            );
            let failed = call(
                "screen_form_save",
                vec![code.into(), json(typed["draft"].clone())],
            );
            raw_exec("DROP TRIGGER block_amendment;", &[]);
            assert!(failed.is_err(), "{code}: the blocked save went through");
            assert_eq!(raw_row(id), original, "{code}: the filed row is as it was");
            assert_eq!(
                snapshots(),
                before,
                "{code}: no snapshot from a failed save"
            );

            // D5: the filed row changed since the amendment began: refused.
            let mut moved: Value = serde_json::from_str(&original.1).unwrap();
            if moved["lifecycle"].is_object() {
                moved["lifecycle"]["updated_at"] = json!("2030-01-01T00:00:00Z");
            } else {
                moved["updated_at"] = json!("2030-01-01T00:00:00Z");
            }
            raw_exec(
                &format!("UPDATE form_drafts SET data_json = ?1 WHERE id = {id}"),
                &[&serde_json::to_string(&moved).unwrap()],
            );
            let refused = call(
                "screen_form_save",
                vec![code.into(), json(typed["draft"].clone())],
            )
            .expect_err("the filed return moved");
            assert!(
                refused.to_string().contains("changed since"),
                "{code}: {refused}"
            );
            raw_exec(
                &format!("UPDATE form_drafts SET data_json = ?1 WHERE id = {id}"),
                &[&original.1],
            );

            // The retry: one save, the snapshot is the original byte for byte
            // and the row holds the amendment.
            let saved = save(code, &typed["draft"]);
            assert_eq!(saved["id"], id, "{code}: the amendment takes the row");
            assert!(saved["draft"].get(AMENDMENT_MARK).is_none(), "{code}");
            let after = raw_row(id);
            assert_eq!(after.0, "Draft", "{code}");
            // The row holds the amendment: a Draft with the amended answer,
            // and the typed amount where the form keeps it.
            let stored: Value = serde_json::from_str(&after.1).unwrap();
            assert_eq!(
                stored["filing_generation"], 2,
                "{code}: the first amendment is the app's second filing generation"
            );
            assert_eq!(
                agent::identity(kind_of(code).unwrap(), &stored)
                    .unwrap()
                    .status,
                FilingStatus::Draft,
                "{code}: the row holds the amendment"
            );
            assert_ne!(after.1, original.1, "{code}");
            let kept = typed["values"][tag.as_str()]
                .as_str()
                .and_then(agent::parse_amount)
                == Some(4242.42);
            assert_eq!(
                after.1.contains("4242.42"),
                kept,
                "{code}: the typed amount"
            );
            assert_eq!(snapshots(), before + 1, "{code}");
            assert_eq!(
                raw_count(&format!(
                    "SELECT COUNT(*) FROM amendment_snapshots WHERE draft_json = '{}'",
                    original.1.replace('\'', "''")
                )),
                1,
                "{code}: the filed original, byte for byte"
            );
            // A second save is an ordinary save of that row.
            save(code, &saved["draft"]);

            // History view: the filed original opens read-only, as filed.
            let reopened = open_for(TIN, code, 2024, period);
            let snapshot = reopened["filed_original"]["id"]
                .as_i64()
                .expect("in its history");
            let view = call_async(
                "screen_form_filed_original",
                vec![code.into(), snapshot.into()],
            )
            .unwrap();
            assert_eq!(view["editable"], false, "{code}");
            assert_eq!(view["filed_original_view"]["status"], "Submitted", "{code}");
            let original_value: Value = serde_json::from_str(&original.1).unwrap();
            let mut shown = view["draft"].clone();
            shown.as_object_mut().unwrap().remove(SAMPLE_MARK);
            assert_eq!(
                numbers_as_f64(&shown),
                numbers_as_f64(&original_value),
                "{code}: the filed version as filed"
            );

            if code == "1601C" {
                // The current amendment can be a test send; the original being printed still keeps its own facts.
                let (_, current_raw) = raw_row(id);
                let mut current: Value = serde_json::from_str(&current_raw).unwrap();
                current["submitted_dry_run"] = json!(true);
                raw_exec(
                    &format!("UPDATE form_drafts SET data_json = ?1 WHERE id = {id}"),
                    &[&serde_json::to_string(&current).unwrap()],
                );
                call(
                    "screen_form_print",
                    vec![code.into(), json(view["draft"].clone())],
                )
                .unwrap();
                let html = captured_preview_html();
                assert!(
                    !html.contains("Test send: not filed"),
                    "a real filed original never takes the amendment's test-send mark"
                );
            }
        }
    }

    #[test]
    fn a_filed_2550q_is_never_saved_over() {
        setup();
        // A sample built for Q1 2025, its mark stripped, after Q1 was filed.
        let built = sample_period(TIN, "2550Q", typed_parts("2550Q", 2025, 3, 15, 1));
        let mut stripped = built["sample"]["draft"].clone();
        stripped.as_object_mut().unwrap().remove(SAMPLE_MARK);
        let opened = open_for(TIN, "2550Q", 2025, 1);
        let id = store_filed("2550Q", &opened["draft"], "Submitted");
        let original = raw_row(id);
        let refused = call("screen_form_save", vec!["2550Q".into(), json(stripped)])
            .expect_err("a stripped sample over a filed 2550Q");
        assert!(refused.to_string().contains("Submitted"), "{refused}");
        // A viewed filed 2550Q with its status and id stripped.
        let viewed = open_for(TIN, "2550Q", 2025, 1);
        let mut forged = with_status(&viewed["draft"], "Draft");
        forged.as_object_mut().unwrap().remove("id");
        let refused = call("screen_form_save", vec!["2550Q".into(), json(forged)])
            .expect_err("a viewed filed 2550Q re-saved");
        assert!(refused.to_string().contains("Submitted"), "{refused}");
        assert_eq!(raw_row(id), original, "the filed 2550Q is untouched");
    }

    #[test]
    fn library_sample_computes_no_penalty_on_any_form() {
        setup();
        let mut failures = Vec::new();
        let mut checked = 0;
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let opened = sample(code);
            let mut amounts = Vec::new();
            penalty_amounts(&opened["draft"], "", &mut amounts);
            for (path, number) in amounts {
                checked += 1;
                // Nothing is payable. 1800's official formula leaves an empty
                // return at (0 - 250,000 exempt) x 6% = -15,000.00, which is
                // no penalty and nothing due.
                let payable = path.ends_with("amount_payable");
                if (payable && number > 0.0) || (!payable && number != 0.0) {
                    failures.push(format!("{code}: {path} = {number}"));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
        assert!(checked > 43, "{checked} penalty amounts checked");
        // The 2551Q page boxes the findings saw at 1,000.00.
        let opened = sample("2551Q");
        for key in ["txt20", "txt21", "txt22", "txt23", "txt24"] {
            let key = format!("frm2551Qv2018:{key}");
            let shown = opened["values"][&key]
                .as_str()
                .unwrap_or_else(|| panic!("{key} shows on the page"));
            assert_eq!(agent::parse_amount(shown).unwrap_or(0.0), 0.0, "{key}");
        }
    }

    #[test]
    fn library_sample_never_reads_or_replaces_a_stored_return() {
        setup();
        let year = sample_year();
        let first_amount = |code: &str| {
            let def = kind_of(code).unwrap().definition();
            def.fillable()
                .find(|entry| {
                    schema_keys(code).contains(&entry.key)
                        && matches!(
                            def.bindings.get(&entry.key).map(|bound| &bound.binding),
                            Some(Binding::Amount { .. })
                        )
                })
                .map(|entry| entry.key.clone())
        };
        // The return the sample would be for, stored first with an amount
        // typed in: its row id and that amount are what a stored-draft read
        // would bring back.
        for code in [
            "1601C", "2551Q", "0619E", "2550Q", "1701", "1702MX", "1702RT", "2000OT", "2200AN",
            "2200C", "2200S", "2552", "2553",
        ] {
            let period = page_period_of(code);
            let opened = open_for(TIN, code, year, period);
            let key = first_amount(code);
            let mut edits = Map::new();
            if code == "0619E" {
                edits.insert("frm0619E:optWithheld:Y".into(), json!("true"));
            }
            if let Some(key) = &key {
                edits.insert(key.clone(), json!("1234.00"));
            }
            let filled = fill(code, &opened["draft"], Value::Object(edits));
            let saved = save(code, &filled["draft"]);
            let stored = open_for(TIN, code, year, period);
            let typed = |values: &Value| {
                key.as_ref().is_some_and(|key| {
                    values[key].as_str().and_then(agent::parse_amount) == Some(1234.0)
                })
            };
            let by_id = stored["draft"]["id"] == saved["id"];
            assert!(by_id || typed(&stored["values"]), "{code}: stored");

            let shown = sample(code);
            assert!(
                shown["draft"]["id"].is_null() && !typed(&shown["values"]),
                "{code}: the sample read the stored return"
            );
            let again = open_for(TIN, code, year, period);
            assert_eq!(
                again["draft"]["id"], stored["draft"]["id"],
                "{code}: untouched"
            );
            assert_eq!(typed(&again["values"]), typed(&stored["values"]), "{code}");
        }
        // 0605's older rows (`form_drafts_v2`) are read when no generic row
        // exists; a sample reads neither.
        let opened = open_for(TIN, "0605", year, 1);
        let def = AgentFormKind::from_code("0605").unwrap().definition();
        let key = def
            .fillable()
            .find(|entry| {
                schema_keys("0605").contains(&entry.key)
                    && matches!(
                        def.bindings.get(&entry.key).map(|bound| &bound.binding),
                        Some(Binding::Amount { .. })
                    )
            })
            .expect("0605 has an amount box")
            .key
            .clone();
        let filled = fill("0605", &opened["draft"], json!({ &key: "1234.00" }));
        let typed: bir_core::forms::form_0605::Form0605Draft =
            serde_json::from_value(filled["draft"].clone()).unwrap();
        with_database(|db| {
            db.save_form_draft_v2(
                TIN,
                "0605",
                u16::try_from(year).unwrap(),
                &FilingPeriod::OpenEnded(1),
                &FilingStatus::Draft,
                &typed,
            )
            .map(|_| ())
            .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        let stored = open_for(TIN, "0605", year, 1);
        assert_eq!(amount(&stored["values"], &key), 1234.0, "0605 v2 row");
        let shown = sample("0605");
        assert_ne!(
            shown["values"][&key].as_str().and_then(agent::parse_amount),
            Some(1234.0),
            "0605: the sample read the v2 row"
        );
    }

    /// The placeholder sample (its period not set) is never saved, queued
    /// or printed, and never replaces the stored return of the period it
    /// was built for. A sample rebuilt for a complete period saves as a
    /// return: a_library_sample_saves_as_its_periods_return_on_every_form.
    #[test]
    fn a_placeholder_sample_is_refused_by_save_queue_and_print() {
        setup();
        let year = sample_year();
        for code in ["1601C", "0619E"] {
            let period = page_period_of(code).max(1);
            let opened = open_for(TIN, code, year, period);
            let key = if code == "1601C" {
                "frm1601c:txtTax14"
            } else {
                "frm0619E:txtTax14"
            };
            let answers = if code == "0619E" {
                json!({"frm0619E:optWithheld:Y": "true", key: "1234.00"})
            } else {
                json!({ key: "1234.00" })
            };
            let filled = fill(code, &opened["draft"], answers);
            let saved = save(code, &filled["draft"]);

            // The sample's draft is for the same TIN, form, year and period.
            let shown = sample(code);
            assert_eq!(shown["year"], year, "{code}");
            assert_eq!(shown["period"], period, "{code}");
            // The mark survives the page's fill and validation.
            let filled = fill(code, &shown["draft"], json!({ key: "5.00" }));
            assert!(
                filled["draft"][SAMPLE_MARK].is_object(),
                "{code}: fill keeps the mark"
            );
            let validated = call_async(
                "screen_form_validate",
                vec![code.into(), json(filled["draft"].clone())],
            )
            .unwrap();
            assert!(
                validated["draft"][SAMPLE_MARK].is_object(),
                "{code}: validate keeps it"
            );
            for name in ["screen_form_save", "screen_form_print", "screen_form_queue"] {
                let refused = call(name, vec![code.into(), json(validated["draft"].clone())]);
                let error = refused.expect_err(name).to_string();
                assert!(error.contains("sample"), "{code} {name}: {error}");
            }
            let stored = open_for(TIN, code, year, period);
            assert_eq!(stored["draft"]["id"], saved["id"], "{code}");
            assert_eq!(
                amount(&stored["values"], key),
                1234.0,
                "{code}: not replaced"
            );
        }
    }

    /// Print preview of a Form library sample (decided 2026-10-22): opens at
    /// once from the page's draft and staged edits, even with no period set,
    /// and stores nothing, on every form with a print sheet.
    #[test]
    fn a_sample_previews_from_the_page_and_stores_no_return() {
        setup();
        let stored = || raw_count("SELECT COUNT(*) FROM form_drafts");
        let before = stored();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            if crate::bir_module::print_slug_for(code).is_none() {
                continue;
            }
            let shown = sample(code);
            let path = call(
                "screen_form_print_sample",
                vec![code.into(), json(shown["draft"].clone()), json(json!({}))],
            )
            .unwrap_or_else(|error| panic!("{code} previews as a sample: {error}"));
            let path = path["path"].as_str().expect("a preview path");
            assert!(
                !std::path::Path::new(path).exists(),
                "{code}: the filled preview is deleted once read: {path}"
            );
            assert_eq!(
                std::path::Path::new(path).parent(),
                Some(
                    bir_core::platform::data_dir()
                        .join(bir_core::rooms::PREVIEWS_DIR)
                        .as_path()
                ),
                "{code}: the preview is in the app's previews folder: {path}"
            );
            assert_eq!(
                stored(),
                before,
                "{code}: a sample's preview stores nothing"
            );
        }

        let sheets = "frm2551Qv2018:txtSheets";
        let shown = sample("2551Q");
        // The open preview follows the sample's edits.
        let synced = call(
            "screen_form_preview_sync",
            vec![
                "2551Q".into(),
                json(shown["draft"].clone()),
                json(json!({ sheets: "4" })),
            ],
        )
        .expect("the preview syncs");
        assert_eq!(
            synced,
            Value::Bool(true),
            "a sample's preview follows edits"
        );
        assert_eq!(stored(), before);

        // A return still prints only once saved: the sample is no return.
        let refused = call(
            "screen_form_print",
            vec!["2551Q".into(), json(shown["draft"].clone())],
        );
        assert!(refused.is_err(), "screen_form_print takes a return");
    }

    /// An unsaved sample keeps one random preview key on this thread: the live update is handed to the
    /// same privacy-safe window the print call opened, never a form/TIN key.
    #[test]
    fn an_unsaved_sample_preview_live_update_uses_its_random_window_key() {
        setup();
        crate::hooks::take_default_print_preview_updates();
        let shown = sample("2551Q");
        call(
            "screen_form_print_sample",
            vec![
                "2551Q".into(),
                json(shown["draft"].clone()),
                json(json!({})),
            ],
        )
        .expect("the unsaved sample preview opens");
        let synced = call(
            "screen_form_preview_sync",
            vec![
                "2551Q".into(),
                json(shown["draft"].clone()),
                json(json!({"frm2551Qv2018:txtSheets": "4"})),
            ],
        )
        .expect("the open unsaved sample preview syncs");
        assert_eq!(synced, Value::Bool(true));
        let updates = crate::hooks::take_default_print_preview_updates();
        assert_eq!(updates.len(), 1, "{updates:?}");
        let key = &updates[0];
        assert!(key.starts_with("2551Q-preview-"), "{key}");
        assert!(crate::hooks::hooks().print_preview_has_live(key), "{key}");
        assert!(!key.contains(TIN), "{key}");
    }

    /// With no live preview window, sync is a cheap false even when the draft argument is malformed:
    /// the window check comes before the draft is parsed or recomputed.
    #[test]
    fn preview_sync_without_a_live_window_is_false_before_parsing_the_draft() {
        setup();
        let synced = call(
            "screen_form_preview_sync",
            vec!["2551Q".into(), HostValue::Null, json(json!({}))],
        )
        .expect("no open preview is false, not an error");
        assert_eq!(synced, Value::Bool(false));
    }

    /// What a sample's preview prints: the page's staged edits, and its held
    /// boxes blank as the page shows them.
    #[test]
    fn a_samples_preview_prints_its_edits_and_its_held_boxes_blank() {
        setup();
        let year = "frm2551Qv2018:txtYear";
        let sheets = "frm2551Qv2018:txtSheets";
        let kind = kind_of("2551Q").unwrap();
        let shown = sample("2551Q");
        assert!(strings(&shown["blank"]).contains(year));
        let printed = |edits: Value| {
            let arguments = args(vec![
                "2551Q".into(),
                json(shown["draft"].clone()),
                json(edits),
            ]);
            let (draft, mark, opened_dry_run, _) =
                draft_with_staged_edits(kind, &arguments).unwrap();
            assert!(mark.is_some(), "the sample's mark");
            with_database(|db| page_print_map(db, kind, &draft, mark.as_ref(), opened_dry_run))
                .unwrap()
                .0
        };
        let fields = printed(json!({ sheets: "3" }));
        assert_eq!(
            fields.get(sheets).map(String::as_str),
            Some("3"),
            "{fields:?}"
        );
        assert_eq!(
            fields.get(year).map(String::as_str),
            Some(""),
            "the held year"
        );
        // The same draft as a return prints its placeholder year.
        let mut unmarked = shown["draft"].clone();
        unmarked.as_object_mut().unwrap().remove(SAMPLE_MARK);
        let whole = with_database(|db| print_map(db, kind, &unmarked))
            .unwrap()
            .0;
        assert_eq!(
            whole.get(year).map(String::as_str),
            Some(sample_year().to_string().as_str()),
            "{whole:?}"
        );
    }

    /// The profile with the facts a filer may leave out left blank.
    fn install_sparse_profile() -> &'static str {
        const SPARSE_TIN: &str = "23456789000000";
        let profile: TaxpayerProfile = serde_json::from_value(json!({
            "id": null,
            "full_name": "Sparse Example Corp",
            "tin": {"segment1": "234", "segment2": "567", "segment3": "890", "branch": "00000"},
            "rdo_code": "",
            "line_of_business": "",
            "registered_address": "",
            "zip_code": "",
            "phone": "",
            "email": "",
            "default_form_type": "1601C",
            "taxpayer_type": "Corporation",
        }))
        .expect("sparse profile parses");
        with_database(|db| {
            db.save_profile(profile)
                .map(|_| ())
                .map_err(|error| HostError::new(error.to_string()))
        })
        .expect("sparse profile saves");
        SPARSE_TIN
    }

    /// Draft fields the sparse profile leaves blank and the full one fills.
    const SPARSE_BLANK_PATHS: &[&str] = &[
        "/rdo_code",
        "/line_of_business",
        "/registered_address",
        "/registered_address_lines/0",
        "/zip_code",
        "/contact_number",
        "/email",
        "/email_address",
    ];

    /// A value a box takes: another of its listed choices, else text.
    fn typed_value(opened: &Value, key: &str) -> String {
        let current = opened["values"][key].as_str().unwrap_or("");
        opened["options"][key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|option| option["value"].as_str())
            .find(|value| !value.is_empty() && *value != current)
            .map(str::to_string)
            .unwrap_or_else(|| other_text(current))
    }

    #[test]
    fn profile_boxes_lock_only_with_a_value_and_open_with_edit_on_every_form() {
        setup();
        let sparse = install_sparse_profile();
        let mut failures = Vec::new();
        let (mut blank_seen, mut filled_seen) = (0, 0);
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let def = kind.definition();
            let period = page_period_of(code);
            let on_screen = schema_keys(code);
            // The boxes bound to a fact the sparse profile leaves out.
            let facts: Vec<&String> = def
                .bindings
                .iter()
                .filter(|(key, bound)| {
                    on_screen.contains(*key)
                        && bound.lock == Some(agent::Lock::Profile)
                        && matches!(&bound.binding, Binding::Text { path, .. }
                            if SPARSE_BLANK_PATHS.contains(&path.as_str()))
                })
                .map(|(key, _)| key)
                .collect();
            let full = open_for(TIN, code, YEAR, period);
            let thin = open_for(sparse, code, YEAR, period);
            for key in &facts {
                let key = key.as_str();
                // Full profile: tucked, locked until Edit, and Edit opens it.
                filled_seen += 1;
                if full["locks"].get(key).is_none()
                    || !strings(&full["profile"]).contains(key)
                    || !strings(&full["profile_edit"]).contains(key)
                {
                    failures.push(format!(
                        "{code}: filled {key} is not a profile box with Edit"
                    ));
                }
                // Sparse profile: an ordinary box, typed like any other.
                blank_seen += 1;
                if thin["locks"].get(key).is_some()
                    || strings(&thin["profile"]).contains(key)
                    || strings(&thin["profile_edit"]).contains(key)
                {
                    failures.push(format!("{code}: blank {key} is locked or tucked"));
                }
                let value = typed_value(&thin, key);
                let typed = fill_unlocked(code, &thin["draft"], json!({ key: value }), &[key]);
                if let Some(reason) = typed["rejected"].get(key) {
                    failures.push(format!("{code}: blank {key} refused: {reason}"));
                }
            }
            // No filled profile box stays locked with no way to edit it.
            for key in strings(&full["profile"]) {
                if def.bindings.contains_key(&key)
                    && !strings(&full["profile_edit"]).contains(&key)
                    && def.box_def(&key).is_some_and(|e| e.required != "computed")
                {
                    failures.push(format!("{code}: {key} cannot be edited"));
                }
            }
            // No table cell is a profile box (the page's Edit is per item).
            for cell in table_cells(code) {
                if strings(&full["profile"]).contains(&cell) {
                    failures.push(format!("{code}: table cell {cell} is a profile box"));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
        assert!(
            blank_seen > 150 && filled_seen > 150,
            "{blank_seen} {filled_seen}"
        );
    }

    #[test]
    fn a_box_typed_where_the_profile_is_blank_stays_open_after_reopening() {
        setup();
        let sparse = install_sparse_profile();
        let (phone, zip) = ("frm2551Qv2018:telNo", "frm2551Qv2018:zipCode");
        let opened = open_for(sparse, "2551Q", YEAR, 3);
        assert_eq!(opened["values"][phone], "");
        assert!(opened["locks"].get(phone).is_none() && opened["locks"].get(zip).is_none());
        let filled = fill_unlocked(
            "2551Q",
            &opened["draft"],
            json!({ phone: "0281234567", zip: "1100" }),
            &[phone, zip],
        );
        assert!(
            filled["rejected"].as_object().unwrap().is_empty(),
            "{}",
            filled["rejected"]
        );
        save("2551Q", &filled["draft"]);
        let reopened = open_for(sparse, "2551Q", YEAR, 3);
        assert!(reopened["draft"]["id"].is_i64(), "the stored return");
        for (key, want) in [(phone, "0281234567"), (zip, "1100")] {
            assert_eq!(reopened["values"][key], want, "{key} kept");
            assert!(reopened["locks"].get(key).is_none(), "{key} still open");
            assert!(
                !strings(&reopened["profile"]).contains(key),
                "{key} not folded"
            );
            assert!(
                !strings(&reopened["profile_edit"]).contains(key),
                "{key} no Edit"
            );
        }
    }

    /// A text value of the same shape as `current`, but different.
    fn other_text(current: &str) -> String {
        if !current.is_empty() && current.chars().all(|c| c.is_ascii_digit()) {
            current
                .chars()
                .map(|c| char::from(b'0' + (c as u8 - b'0' + 1) % 10))
                .collect()
        } else {
            "EDITED ON THIS RETURN".to_string()
        }
    }

    /// The test profile changed later: a new RDO, address, ZIP, phone and
    /// email, as the filer changes them in the profile editor.
    fn change_profile() -> Value {
        with_database(|db| {
            let mut profile = db
                .get_profile_by_tin(TIN)
                .map_err(|error| HostError::new(error.to_string()))?
                .expect("profile");
            profile.rdo_code = "043".into();
            profile.registered_address = "2 New Street, Makati City".into();
            profile.zip_code = "1200".into();
            profile.phone = "0287654321".into();
            profile.email = "accounts@example.com".into();
            db.save_profile(profile)
                .map(|saved| serde_json::to_value(saved).unwrap())
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap()
    }

    /// Decided 2026-10-17: a stored Draft follows the current tax profile in
    /// every profile box the filer did not edit on it, quietly, when it
    /// opens. On every form: nothing moves while the profile is unchanged;
    /// after a change each profile box of the reopened draft shows what a
    /// brand-new return shows (the oracle), the change is saved, and the
    /// page lists what changed.
    #[test]
    fn a_stored_draft_follows_a_later_profile_change_on_every_form() {
        setup();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            save(code, &open(code, page_period_of(code))["draft"]);
            let again = open(code, page_period_of(code));
            assert_eq!(again["profile_updates"], json!([]), "{code}: nothing moved");
        }
        change_profile();
        let mut followed = 0;
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let reopened = open(code, page_period_of(code));
            let fresh = open_for(TIN, code, YEAR + 1, page_period_of(code));
            assert!(fresh["draft"]["id"].is_null(), "{code}: a brand-new return");
            for key in strings(&fresh["profile"]) {
                assert_eq!(
                    reopened["values"][&key], fresh["values"][&key],
                    "{code}: {key} follows the profile"
                );
            }
            let notes = strings(&reopened["profile_updates"]);
            if notes.iter().any(|note| note.starts_with("RDO 039 → 043")) {
                followed += 1;
            }
            // Saved: opening it once more changes nothing further.
            let third = open(code, page_period_of(code));
            assert_eq!(third["profile_updates"], json!([]), "{code}: saved");
            assert_eq!(third["values"], reopened["values"], "{code}");
        }
        assert!(followed >= 30, "{followed} forms say RDO 039 → 043");
    }

    /// Rewrite a stored 0619E row's JSON as another writer would.
    fn rewrite_row(id: i64, change: impl FnOnce(&mut Value)) {
        let (_, raw) = raw_row(id);
        let mut data: Value = serde_json::from_str(&raw).unwrap();
        change(&mut data);
        raw_exec(
            &format!("UPDATE form_drafts SET data_json = ?1 WHERE id = {id}"),
            &[&serde_json::to_string(&data).unwrap()],
        );
    }

    /// The test profile's RDO set to `rdo`, as the profile editor saves it.
    fn set_profile_rdo(rdo: &str) {
        with_database(|db| {
            let mut profile = db
                .get_profile_by_tin(TIN)
                .map_err(|error| HostError::new(error.to_string()))?
                .expect("profile");
            profile.rdo_code = rdo.into();
            db.save_profile(profile)
                .map(|_| ())
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
    }

    /// Strip a stored 0619E row's baseline, as a draft saved before
    /// baselines existed.
    fn make_legacy(id: i64) {
        rewrite_row(id, |data| {
            data.as_object_mut().unwrap().remove("profile_baseline");
        });
    }

    /// Only a profile CHANGE moves a box, and only a box that still holds
    /// what the profile gave it (its baseline). A draft saved before
    /// baselines existed is never changed on open: its boxes that differ
    /// from the profile are listed ("RDO 043 (profile 039)") for "Use
    /// profile values", and the profile becomes its baseline when it is
    /// next saved (opening writes nothing, so its updated_at does not move).
    /// A value another writer put in a profile box without marking an edit
    /// (the desktop agent, an XML import) is never replaced.
    #[test]
    fn only_a_later_profile_change_moves_a_box_still_holding_the_profiles_value() {
        setup();
        let (code, rdo) = ("0619E", "frm0619E:txtRDOCode");
        let stored = |month: i64| {
            let id = save(code, &open(code, month)["draft"])["id"]
                .as_i64()
                .unwrap();
            let (_, raw) = raw_row(id);
            let data: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(
                data["profile_baseline"]["/rdo_code"], "039",
                "saved with its baseline"
            );
            id
        };
        // A legacy draft whose RDO differs from the profile, no edit marked.
        let legacy = stored(3);
        make_legacy(legacy);
        rewrite_row(legacy, |data| data["rdo_code"] = json!("043"));
        let before = raw_row(legacy);
        let opened = open(code, 3);
        assert_eq!(opened["values"][rdo], "043", "never changed on open");
        assert_eq!(opened["profile_updates"], json!([]));
        assert_eq!(opened["profile_differs"], json!(["RDO 043 (profile 039)"]));
        assert_eq!(
            opened["draft"]["profile_baseline"]["/rdo_code"], "039",
            "the profile becomes its baseline in the draft"
        );
        assert_eq!(raw_row(legacy), before, "opening writes nothing");
        // A legacy draft equal to the profile: nothing to list; saved, it
        // keeps the baseline and follows later changes.
        let equal = stored(5);
        make_legacy(equal);
        let opened = open(code, 5);
        assert_eq!(opened["profile_differs"], json!([]));
        save(code, &opened["draft"]);
        // A value another writer put in, no edit marked.
        let written = stored(6);
        rewrite_row(written, |data| data["rdo_code"] = json!("050"));

        set_profile_rdo("044");
        let first = open(code, 3);
        assert_eq!(
            first["values"][rdo], "043",
            "a divergent legacy value stays"
        );
        assert_eq!(first["profile_differs"], json!(["RDO 043 (profile 044)"]));
        let second = open(code, 5);
        assert_eq!(second["values"][rdo], "044", "follows the later change");
        assert_eq!(second["profile_updates"], json!(["RDO 039 → 044"]));
        let before = raw_row(written);
        let third = open(code, 6);
        assert_eq!(
            third["values"][rdo], "050",
            "another writer's value survives"
        );
        assert_eq!(third["profile_updates"], json!([]));
        assert_eq!(third["profile_differs"], json!([]));
        assert_eq!(
            raw_row(written),
            before,
            "a baseline-only change writes nothing (updated_at stays)"
        );
    }

    /// "Use profile values" on a legacy draft whose boxes differ from the
    /// profile: every unedited profile box takes the profile's value, an
    /// edited one keeps its edit, nothing is saved by the action itself,
    /// and once saved the boxes follow later profile changes.
    #[test]
    fn use_profile_values_applies_them_and_they_follow_from_then_on() {
        setup();
        let (code, rdo, phone) = ("0619E", "frm0619E:txtRDOCode", "frm0619E:txtTelNum");
        let opened = open(code, 3);
        // The filer's own phone on this return.
        let edited = fill_unlocked(
            code,
            &opened["draft"],
            json!({ phone: "0299999999" }),
            &[phone],
        );
        assert_eq!(edited["rejected"], json!({}));
        let id = save(code, &edited["draft"])["id"].as_i64().unwrap();
        make_legacy(id);
        rewrite_row(id, |data| data["rdo_code"] = json!("043"));
        let opened = open(code, 3);
        assert_eq!(opened["profile_differs"], json!(["RDO 043 (profile 039)"]));
        let before = raw_row(id);
        let used = call(
            "screen_form_use_profile",
            vec![
                code.into(),
                YEAR.into(),
                3.into(),
                json(opened["draft"].clone()),
            ],
        )
        .unwrap();
        assert_eq!(used["values"][rdo], "039", "the profile's RDO");
        assert_eq!(
            used["values"][phone], "0299999999",
            "the edit on this return stays"
        );
        assert_eq!(raw_row(id), before, "the action saves nothing itself");
        save(code, &used["draft"]);
        let reopened = open(code, 3);
        assert_eq!(reopened["values"][rdo], "039");
        assert_eq!(reopened["profile_differs"], json!([]));
        set_profile_rdo("044");
        let later = open(code, 3);
        assert_eq!(later["values"][rdo], "044", "it follows now");
        assert_eq!(later["values"][phone], "0299999999");
    }

    /// An amended return is a copy of a filed one: it does not inherit the
    /// filed return's baseline, so a profile change since filing moves
    /// nothing in it; its differing boxes are listed for "Use profile
    /// values" instead.
    #[test]
    fn an_amendment_lists_what_differs_from_the_profile_and_moves_nothing() {
        setup();
        let (code, rdo) = ("0619E", "frm0619E:txtRDOCode");
        let kind = kind_of(code).unwrap();
        let filed = store_filed(code, &open(code, 6)["draft"], "Submitted");
        let (_, raw) = raw_row(filed);
        let filed_json: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(filed_json["profile_baseline"]["/rdo_code"], "039");
        let copy = agent::amended_copy(kind, &filed_json).unwrap();
        assert!(
            copy.get("profile_baseline").is_none(),
            "no baseline: {copy}"
        );
        set_profile_rdo("044");
        let amended = call_async(
            "screen_form_amend",
            vec![TIN.into(), code.into(), YEAR.into(), 6.into()],
        )
        .unwrap();
        assert_eq!(amended["values"][rdo], "039", "as filed");
        assert_eq!(amended["profile_differs"], json!(["RDO 039 (profile 044)"]));
        assert!(amended["profile_updates"].is_null() || amended["profile_updates"] == json!([]));
    }

    /// The quiet save on open never makes a draft unopenable: with the
    /// store refusing writes, a draft that follows a profile change still
    /// opens, followed in memory, and nothing is written.
    #[test]
    fn a_draft_opens_when_its_quiet_save_fails() {
        setup();
        let (code, rdo) = ("0619E", "frm0619E:txtRDOCode");
        let id = save(code, &open(code, 3)["draft"])["id"].as_i64().unwrap();
        set_profile_rdo("044");
        let before = raw_row(id);
        raw_exec("PRAGMA query_only = ON", &[]);
        let opened = call_async(
            "screen_form_open",
            vec![TIN.into(), code.into(), YEAR.into(), 3.into()],
        );
        raw_exec("PRAGMA query_only = OFF", &[]);
        let opened = opened.expect("opens although the save failed");
        assert_eq!(opened["draft"]["id"], id);
        assert_eq!(opened["values"][rdo], "044", "followed in memory");
        assert_eq!(opened["profile_updates"], json!(["RDO 039 → 044"]));
        assert_eq!(raw_row(id), before, "nothing was written");
    }

    /// A box the filer edited on the return keeps the edit when the profile
    /// changes; the unedited ones follow, the note says what changed, and
    /// the profile never takes the return's edit (Rule 0). A queued return
    /// never changes.
    #[test]
    fn a_profile_change_keeps_the_returns_own_edits_and_never_moves_a_queued_return() {
        setup();
        let code = "1601C";
        let (address, rdo, email) = ("frm1601c:txtAddress", "frm1601c:txtRDOCode", "txtEmail");
        let opened = open(code, 3);
        assert_eq!(opened["values"][rdo], "039");
        let edited = "9 EDITED ROAD, PASIG CITY";
        let filled = fill_unlocked(
            code,
            &opened["draft"],
            json!({ address: edited }),
            &[address],
        );
        assert_eq!(filled["rejected"], json!({}));
        assert_eq!(
            profile_edits(&filled["draft"]),
            BTreeSet::from([address.to_string()]),
            "the Edit is recorded on the return"
        );
        save(code, &filled["draft"]);
        // A queued return, from before the profile changes.
        let queued = open("0619E", 4);
        let queued_id = store_filed("0619E", &queued["draft"], "Queued");
        let queued_row = raw_row(queued_id);

        let profile = change_profile();
        let reopened = open(code, 3);
        assert_eq!(reopened["values"][rdo], "043", "the unedited RDO follows");
        assert_eq!(reopened["values"][email], "accounts@example.com");
        assert!(
            reopened["values"][address]
                .as_str()
                .is_some_and(|shown| shown.eq_ignore_ascii_case(edited)),
            "the edited address is kept: {}",
            reopened["values"][address]
        );
        let notes = strings(&reopened["profile_updates"]);
        assert!(notes.contains("RDO 039 → 043"), "{notes:?}");
        assert!(
            notes.contains("Email Address books@example.com → accounts@example.com"),
            "{notes:?}"
        );
        assert!(
            !notes
                .iter()
                .any(|note| note.starts_with("Registered Address")),
            "{notes:?}"
        );
        // Saved quietly: the stored row has it, and the edit is still marked.
        let stored = call(
            "get_form_draft",
            vec![TIN.into(), code.into(), YEAR.into(), 3.into()],
        )
        .unwrap();
        assert_eq!(stored["rdo_code"], "043", "{stored}");
        assert_eq!(stored["profile_edits"], json!([address]));
        // Rule 0: the profile keeps its own address.
        assert_eq!(profile["registered_address"], "2 New Street, Makati City");
        let after = with_database(|db| {
            db.get_profile_by_tin(TIN)
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap()
        .unwrap();
        assert_eq!(after.registered_address, "2 New Street, Makati City");
        // The queued return: untouched, row and page alike.
        let shown = open("0619E", 4);
        assert_eq!(shown["status"], "Queued");
        assert_eq!(
            shown["values"]["frm0619E:txtRDOCode"], "039",
            "a queued return never changes"
        );
        assert_eq!(shown["profile_updates"], json!([]));
        assert_eq!(
            raw_row(queued_id),
            queued_row,
            "its stored row is unchanged"
        );
    }

    #[test]
    fn an_edited_profile_box_stays_on_this_return_and_never_reaches_the_profile() {
        setup();
        let before = with_database(|db| {
            db.get_profile_by_tin(TIN)
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap()
        .expect("profile");
        let before = serde_json::to_value(&before).unwrap();
        let mut failures = Vec::new();
        let (mut edited, mut selects) = (0, 0);
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let def = kind.definition();
            let period = page_period_of(code);
            let opened = open(code, period);
            let mut edits = Map::new();
            let mut by_path: BTreeMap<String, String> = BTreeMap::new();
            for key in strings(&opened["profile_edit"]) {
                let text = matches!(
                    def.bindings.get(&key).map(|bound| &bound.binding),
                    Some(Binding::Text { date: None, .. })
                );
                let shape = def
                    .box_def(&key)
                    .map(|e| e.kind.clone())
                    .unwrap_or_default();
                if text && (shape == "text" || shape.contains("select")) {
                    selects += usize::from(shape.contains("select"));
                    // Two boxes of one draft field (an RDO drawn as a select
                    // and as text) take one value.
                    let path = bound_paths(def, &key).first().map(|p| p.to_string());
                    let value = path
                        .as_ref()
                        .and_then(|path| by_path.get(path).cloned())
                        .unwrap_or_else(|| typed_value(&opened, &key));
                    if let Some(path) = path {
                        by_path.insert(path, value.clone());
                    }
                    edits.insert(key.clone(), Value::String(value));
                }
            }
            if edits.is_empty() {
                continue;
            }
            let keys: Vec<&str> = edits.keys().map(String::as_str).collect();
            // Without Edit the page's fill keeps refusing a profile-locked box.
            let refused = fill(code, &opened["draft"], Value::Object(edits.clone()));
            for key in &keys {
                if agent::has_profile_lock(def, key) && refused["rejected"].get(*key).is_none() {
                    failures.push(format!("{code}: {key} was written without Edit"));
                }
            }
            let filled = fill_unlocked(code, &opened["draft"], Value::Object(edits.clone()), &keys);
            for (key, reason) in filled["rejected"].as_object().unwrap() {
                failures.push(format!("{code}: {key} refused after Edit: {reason}"));
            }
            save(code, &filled["draft"]);
            let reopened = open(code, period);
            for (key, value) in &edits {
                let want = value.as_str().unwrap();
                let shown = reopened["values"][key].as_str().unwrap_or("");
                if shown.trim().eq_ignore_ascii_case(want) {
                    edited += 1;
                } else {
                    failures.push(format!("{code}: {key} reopened as `{shown}`, not `{want}`"));
                }
                // Still the profile's box: folded, locked until Edit again.
                if reopened["locks"].get(key).is_none()
                    || !strings(&reopened["profile_edit"]).contains(key)
                {
                    failures.push(format!("{code}: edited {key} lost its profile look"));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
        assert!(edited > 43, "{edited} edited profile boxes");
        assert!(selects > 5, "{selects} RDO selects edited");
        // Rule 0: the return's edits never reach the profile.
        let after = with_database(|db| {
            db.get_profile_by_tin(TIN)
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap()
        .expect("profile");
        assert_eq!(serde_json::to_value(&after).unwrap(), before);
    }

    /// Profile boxes the page still leaves in an "Additional details" group,
    /// out of paper order: placing them is each form's own fix (rule 3),
    /// so those forms' R2.0 stays open. A new one fails this test. Less 13
    /// for 1701, 1701A and 1701MS (PR 7): their layouts place items 5, 7 and
    /// 10 where the sheet prints them, hide the later pages' header copies
    /// and put Line of Business in Not on the printed sheet.
    const PROFILE_BOXES_NOT_YET_PLACED: &[&str] = &[];

    #[test]
    fn every_filled_profile_box_is_folded_or_offers_edit_in_paper_order() {
        setup();
        let mut unplaced = Vec::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let opened = open(code, page_period_of(code));
            let editable = strings(&opened["profile_edit"]);
            let form = schema_entry(code).expect("schema entry");
            let items = form["parts"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|part| part["items"].as_array().into_iter().flatten());
            for item in items {
                let label = item["l"].as_str().unwrap_or("");
                for field in item["f"].as_array().into_iter().flatten() {
                    let key = field["k"].as_str().unwrap_or("");
                    if editable.contains(key)
                        && field["t"] != "hidden"
                        && label == "Additional details"
                    {
                        unplaced.push(format!("{code} {key}"));
                    }
                }
            }
        }
        unplaced.sort();
        let mut expected = PROFILE_BOXES_NOT_YET_PLACED.to_vec();
        expected.sort_unstable();
        assert_eq!(unplaced, expected, "{unplaced:#?}");
    }

    #[test]
    fn a_box_the_profile_filled_stays_locked_without_edit_on_every_form() {
        setup();
        let mut failures = Vec::new();
        let (mut checked, mut reported) = (0, 0);
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let def = kind.definition();
            let period = page_period_of(code);
            // The draft the profile alone makes, read straight from its fields.
            let alone = with_database(|db| {
                let profile = db.get_profile_by_tin(TIN).unwrap().expect("profile");
                let period = page_period(code, period).map_err(HostError::new)?;
                load_draft(db, kind, &profile, YEAR as u16, period, true, None)
                    .map_err(HostError::new)
            })
            .unwrap();
            let opened = open(code, period);
            let on_screen = schema_keys(code);
            for (key, bound) in &def.bindings {
                let path = match &bound.binding {
                    Binding::Text { path, .. }
                    | Binding::Amount { path, .. }
                    | Binding::Whole { path, .. } => path,
                    Binding::Choice { .. } => continue,
                };
                let filled = match alone.pointer(path) {
                    Some(Value::String(text)) => !text.trim().chars().all(|c| c == '0'),
                    Some(Value::Number(number)) => number.as_f64() != Some(0.0),
                    _ => false,
                };
                if bound.lock != Some(agent::Lock::Profile) || !on_screen.contains(key) || !filled {
                    continue;
                }
                checked += 1;
                if opened["locks"].get(key).is_none() {
                    failures.push(format!("{code}: {key} ({path}) is open without Edit"));
                }
                let typed = fill(code, &opened["draft"], json!({ key: "SOMEONE ELSE INC" }));
                if typed["rejected"].get(key).is_none() {
                    failures.push(format!("{code}: {key} ({path}) took an edit without Edit"));
                }
            }
            // Every box the host reports as the profile's, core-locked or
            // matched by key (the filer's own name), refuses an edit too.
            let profile_reason = agent::Lock::Profile.reason();
            for (key, reason) in opened["locks"].as_object().unwrap() {
                if reason.as_str() != Some(profile_reason) {
                    continue;
                }
                reported += 1;
                let typed = fill(code, &opened["draft"], json!({ key: "SOMEONE ELSE INC" }));
                if typed["rejected"].get(key).is_none() {
                    failures.push(format!("{code}: reported {key} took an edit without Edit"));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
        assert!(checked > 200, "{checked} profile boxes checked");
        assert!(reported > checked, "{reported} reported profile boxes");
    }

    /// Pre-existing boxes that are locked and blank with no visible reason,
    /// each with the form group that fixes it (`CODE key: reason | PR n`).
    const LOCKED_AND_BLANK_NOT_YET_FIXED: &str =
        include_str!("screen_form_module/locked_and_blank.txt");
    const LOCKED_AND_BLANK_INTENTIONAL: &str =
        include_str!("screen_form_module/locked_and_blank_intentional.txt");

    /// Every on-screen box with its schema type and computed flag.
    fn screen_fields(code: &str) -> Vec<(String, String, bool)> {
        let form = schema_entry(code).expect("schema entry");
        let mut out = Vec::new();
        let items = form["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|part| part["items"].as_array().into_iter().flatten());
        for item in items {
            for field in item["f"].as_array().into_iter().flatten() {
                out.push((
                    field["k"].as_str().unwrap_or("").to_string(),
                    field["t"].as_str().unwrap_or("").to_string(),
                    field["c"].as_bool().unwrap_or(false),
                ));
            }
            let cols = item["cols"].as_array();
            for row in item["keys"].as_array().into_iter().flatten() {
                for (c, key) in row.as_array().into_iter().flatten().enumerate() {
                    let col = cols.and_then(|cols| cols.get(c));
                    out.push((
                        key.as_str().unwrap_or("").to_string(),
                        col.and_then(|col| col["t"].as_str())
                            .unwrap_or("")
                            .to_string(),
                        col.and_then(|col| col["c"].as_bool()).unwrap_or(false),
                    ));
                }
            }
        }
        out
    }

    /// Boxes that are locked AND blank with no visible reason. A locked box
    /// must show its value (computed, profile, a real return's period) or
    /// say what turns it on (`needs`). Grouped by the boxes' own form group.
    /// None may be silent: each one's lock note (`lock_notes`, drawn under
    /// its item by form_page.js `lockNotesFor`) must be filer words; one
    /// that is not is marked SILENT, which no pinned line can match.
    fn locked_and_blank(opened: &Value, code: &str, ticks: bool) -> Vec<String> {
        let mut out = Vec::new();
        let locked = |key: &str| opened["locks"][key].as_str();
        let ticked = |key: &str| opened["values"][key].as_str() == Some("true");
        // A reason counts where the page draws it: in the box, beside a tick
        // box, under a radio group (form_page.js `reasonFor`): a sample's
        // held box, a printed box the filer cannot fill (`whys`), or a box
        // waiting for another box of its row. The TIN boxes (form_page.js
        // `isTinItem`, drawn by `tinBoxes`) draw no reason, so a `waits`
        // there would not show.
        let reason = |key: &str, draws: bool| {
            opened["needs"].get(key).is_some()
                || opened["whys"].get(key).is_some()
                || (draws && opened["waits"].get(key).is_some())
        };
        let drawn = |key: &str| {
            opened["lock_notes"][key].as_str().is_some_and(|note| {
                !note.is_empty()
                    && !note.contains('`')
                    && !note.contains('/')
                    && !note.contains("frm")
                    && !note.contains("field map")
                    && Some(note) != locked(key)
            })
        };
        let mut out_push = |key: &str, entry: String| {
            out.push(if drawn(key) {
                entry
            } else {
                format!("{entry} SILENT: no lock note drawn")
            });
        };
        let form = schema_entry(code).expect("schema entry");
        let items = form["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|part| part["items"].as_array().into_iter().flatten());
        let mut boxes: Vec<(String, String, bool)> = Vec::new();
        for item in items {
            let fields: Vec<(String, String)> = item["f"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| {
                    (
                        f["k"].as_str().unwrap_or("").to_string(),
                        f["t"].as_str().unwrap_or("").to_string(),
                    )
                })
                .collect();
            // form_page.js `isTinItem`, on the boxes it draws (hidden ones
            // left out, as `withoutHidden` does): three to five text or
            // number boxes, the item's label matching /\bTIN\b|Identification/i
            // or a box's `${label} ${key}` matching /\bTIN\d?\b|txtTIN/i.
            let tin_item = {
                // `\b<word>\b` in a JavaScript regex: a token between
                // non-word characters (word: ASCII letter, digit or `_`).
                let tokens = |text: &str| -> Vec<String> {
                    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                        .map(str::to_ascii_lowercase)
                        .collect()
                };
                let label = item["l"].as_str().unwrap_or("");
                let shown: Vec<&Value> = item["f"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|f| f["t"] != "hidden")
                    .collect();
                let box_named = |f: &Value| {
                    let text = format!(
                        "{} {}",
                        f["l"].as_str().unwrap_or(""),
                        f["k"].as_str().unwrap_or("")
                    );
                    text.to_ascii_lowercase().contains("txttin")
                        || tokens(&text).iter().any(|w| {
                            w == "tin"
                                || (w.len() == 4
                                    && w.starts_with("tin")
                                    && w.as_bytes()[3].is_ascii_digit())
                        })
                };
                let named = tokens(label).iter().any(|w| w == "tin")
                    || label.to_ascii_lowercase().contains("identification")
                    || shown.iter().any(|f| box_named(f));
                named
                    && (3..=5).contains(&shown.len())
                    && shown.iter().all(|f| f["t"] == "text" || f["t"] == "int")
            };
            // A radio group is one box: shut and blank when every radio is
            // locked and none is ticked.
            let radios: Vec<&String> = fields
                .iter()
                .filter(|(_, t)| t == "radio")
                .map(|(k, _)| k)
                .collect();
            if ticks
                && !radios.is_empty()
                && radios.iter().all(|k| locked(k).is_some())
                && !radios.iter().any(|k| ticked(k))
                && !radios.iter().any(|k| reason(k, true))
            {
                out_push(
                    radios[0],
                    format!(
                        "{code} {} (radio group): {}",
                        radios[0],
                        locked(radios[0]).unwrap_or("")
                    ),
                );
            }
            boxes.extend(
                fields
                    .into_iter()
                    .filter(|(_, t)| t != "radio")
                    .map(|(k, t)| (k, t, !tin_item)),
            );
            let cols = item["cols"].as_array();
            for row in item["keys"].as_array().into_iter().flatten() {
                for (c, key) in row.as_array().into_iter().flatten().enumerate() {
                    let t = cols
                        .and_then(|cols| cols.get(c))
                        .and_then(|col| col["t"].as_str())
                        .unwrap_or("");
                    let t = if t == "radio" { "chk" } else { t };
                    boxes.push((key.as_str().unwrap_or("").to_string(), t.to_string(), true));
                }
            }
        }
        let recompute_gated: std::collections::BTreeSet<&str> = AgentFormKind::from_code(code)
            .map(|kind| bir_core::forms::agent::gated_rows::keys(kind))
            .unwrap_or_default()
            .into_iter()
            .collect();
        for (key, t, draws) in boxes {
            let Some(why) = locked(&key) else {
                continue;
            };
            // This pull request's recompute gates intentionally shut a blank
            // box with the official opening condition; their own tests cover
            // refusal, clearing and the note. They are not the legacy silent
            // blanks this regression list pins.
            if recompute_gated.contains(key.as_str()) {
                continue;
            }
            if t == "hidden" || reason(&key, draws) {
                continue;
            }
            if t == "chk" {
                if ticks && !ticked(&key) {
                    out_push(&key, format!("{code} {key} (tick box): {why}"));
                }
                continue;
            }
            // A computed amount shows 0.00 (form_page.js `isComputedBox`).
            let computed = why.starts_with("computed");
            let shown = opened["values"][&key].as_str().unwrap_or("").trim();
            if shown.is_empty() && !(computed && t == "money") {
                out_push(&key, format!("{code} {key}: {why}"));
            }
        }
        out
    }

    #[test]
    fn a_lock_note_is_filer_words() {
        use bir_core::forms::agent::Lock;
        assert_eq!(lock_note("computed by BIR's own formulas"), NOTE_COMPUTED);
        assert_eq!(lock_note("computed from the year-end month"), NOTE_COMPUTED);
        assert_eq!(lock_note(Lock::Profile.reason()), NOTE_PROFILE);
        assert_eq!(lock_note(Lock::Identity.reason()), NOTE_IDENTITY);
        assert_eq!(lock_note("repeats `frm1:txtA`; fill it there"), NOTE_REPEAT);
        assert_eq!(
            lock_note("repeats the official field `txtEmail`, which this page cannot write"),
            NOTE_NOT_YET
        );
        assert_eq!(
            lock_note(
                "cannot be filled here: not written by this app's field map for any sample draft"
            ),
            NOTE_NOT_YET
        );
        // "It will be added" only where a form group is assigned to open
        // the box: 0605's quarter boxes were (PR 9 opened them), and 2551Q's
        // repeated email was (PR 1). 2200A's Schedule 1 tick box is still
        // assigned (PR 11).
        // With every form group (PR 1 to PR 11) merged, the pinned list
        // assigns no box to a group any more, so no box says "It will be
        // added": 2200A's Schedule 1 tick box, the last example, was opened
        // by PR 11 and now reads as not yet fillable.
        assert!(
            !ASSIGNED_SHUT_BOXES
                .lines()
                .any(|line| !line.starts_with('#') && line.contains(" | ")),
            "no box is still assigned to a form group"
        );
        assert!(!assigned_to_open("2551Q", "txtEmail#occurrence-1"));
        assert!(!assigned_to_open(
            "2200A",
            "frm2200Av2020:txtSched1_xa_others1_Check"
        ));
        assert!(!assigned_to_open("0605", "itemQuarter_1"));
        assert!(!assigned_to_open("2551Q", "txtEmail"));
        assert!(!assigned_to_open("0619E", "txtEmail#occurrence-1"));
        assert_eq!(
            lock_note_for(
                "2200A",
                "frm2200Av2020:txtSched1_xa_others1_Check",
                "cannot be filled here: written by the app without a draft field (a constant or the period)"
            ),
            NOTE_NOT_YET
        );
        assert_eq!(
            lock_note_for(
                "0619E",
                "frm0619E:txtNowhere",
                "repeats the official field `txtX`, which this page cannot write"
            ),
            NOTE_NOT_YET
        );
        assert_eq!(
            lock_note_for(
                "2551Q",
                "txtEmail#occurrence-1",
                "computed by BIR's own formulas"
            ),
            NOTE_COMPUTED
        );
        // 2551Q's Item 11 email (PR 1): a profile box now, its note says so.
        setup();
        let opened = open_for(TIN, "2551Q", YEAR, page_period_of("2551Q"));
        assert_eq!(opened["lock_notes"]["txtEmail#occurrence-1"], NOTE_PROFILE);
    }

    #[test]
    fn no_box_is_locked_and_blank_without_a_reason_on_every_form() {
        setup();
        let sparse = install_sparse_profile();
        let mut found = BTreeSet::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let period = page_period_of(code);
            for opened in [
                open_for(TIN, code, YEAR, period),
                open_for(sparse, code, YEAR, period),
            ] {
                found.extend(locked_and_blank(&opened, code, true));
            }
            // A sample, before and after its filer sets the period.
            found.extend(locked_and_blank(&sample(code), code, true));
            let set = sample_period(TIN, code, typed_parts(code, 2024, 3, 15, 1));
            found.extend(locked_and_blank(&set["sample"], code, true));
        }
        let found: Vec<String> = found.into_iter().collect();
        let mut expected: Vec<String> = LOCKED_AND_BLANK_NOT_YET_FIXED
            .lines()
            .chain(LOCKED_AND_BLANK_INTENTIONAL.lines())
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .map(|line| {
                line.rsplit_once(" | ")
                    .map_or(line, |(entry, _)| entry)
                    .to_string()
            })
            .collect();
        expected.sort();
        let new: Vec<&String> = found.iter().filter(|e| !expected.contains(e)).collect();
        let fixed: Vec<&String> = expected.iter().filter(|e| !found.contains(e)).collect();
        assert!(
            new.is_empty() && fixed.is_empty(),
            "locked and blank, not pinned: {new:#?}\npinned but fixed (remove the line): {fixed:#?}"
        );
    }

    /// Email boxes a profile without an email still leaves shut, and why:
    /// none of them is a profile lock (those open when the profile is
    /// blank); each is a lock of its own form's, for its group to fix.
    ///
    /// Less 2 for 1701MS (PR 7): items 9A and 9B are bound to the email
    /// fields now (agent::probe CASE_FOLLOWS_ANOTHER_FIELD), so a blank
    /// profile email leaves 9A open.
    const EMAIL_BOXES_SHUT_FOR_OTHER_REASONS: &[&str] = &[];

    #[test]
    fn an_email_box_the_profile_leaves_blank_is_open_on_every_form() {
        setup();
        let sparse = install_sparse_profile();
        let profile_reason = agent::Lock::Profile.reason();
        let mut shut = Vec::new();
        let mut open_boxes = 0;
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let opened = open_for(sparse, code, YEAR, page_period_of(code));
            for (key, t) in screen_types(code) {
                if !key.to_ascii_lowercase().contains("email") || t == "hidden" {
                    continue;
                }
                match opened["locks"][&key].as_str() {
                    None => open_boxes += 1,
                    Some(reason) => {
                        assert!(
                            !reason.contains(profile_reason)
                                && !reason.contains("from the tax profile"),
                            "{code}: {key} keeps a profile lock: {reason}"
                        );
                        shut.push(format!("{code} {key}: {reason}"));
                    }
                }
            }
        }
        shut.sort();
        let mut expected = EMAIL_BOXES_SHUT_FOR_OTHER_REASONS.to_vec();
        expected.sort_unstable();
        assert_eq!(shut, expected, "{shut:#?}");
        assert!(open_boxes > 30, "{open_boxes} open email boxes");
    }

    #[test]
    fn a_text_box_the_schema_typed_as_money_is_text_on_every_form() {
        let mut checked = 0;
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let def = kind.definition();
            let form = schema_entry(code).unwrap();
            let fields = form["parts"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|part| part["items"].as_array().into_iter().flatten())
                .flat_map(|item| item["f"].as_array().into_iter().flatten());
            for field in fields {
                let key = field["k"].as_str().unwrap_or("");
                if let Some(Binding::Text { .. }) = def.bindings.get(key).map(|b| &b.binding) {
                    checked += 1;
                    assert_ne!(field["t"], "money", "{code}: {key} is a text field");
                }
            }
        }
        assert!(checked > 500, "{checked}");
        // Table cells too: a text-bound cell is never drawn as pesos.
        let mut cells = 0;
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let def = kind.definition();
            let table = table_cells(code);
            for (key, t, _) in screen_fields(code) {
                if table.contains(&key)
                    && matches!(
                        def.bindings.get(&key).map(|b| &b.binding),
                        Some(Binding::Text { .. })
                    )
                {
                    cells += 1;
                    assert_ne!(t, "money", "{code}: cell {key} is text");
                }
            }
        }
        assert!(cells > 50, "{cells} text cells");
        let tax_bracket = screen_fields("2200S")
            .into_iter()
            .find(|(key, _, _)| key.ends_with("txtsched1TaxBracket0"))
            .expect("2200S tax bracket cell");
        assert_eq!(tax_bracket.1, "text");
        // The ones the review found drawn as peso boxes.
        for (code, key) in [
            ("2550Q", "frm2550qv2024:taxpayerContactNumber"),
            ("2200C", "frm2200C:txtPg1Pt1I9ContactNumber"),
            ("1701MS", "frm1701MS:txtTaxpayerNo8a"),
        ] {
            let form = schema_entry(code).unwrap();
            let field = form["parts"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|part| part["items"].as_array().into_iter().flatten())
                .flat_map(|item| item["f"].as_array().into_iter().flatten())
                .find(|field| field["k"] == key)
                .unwrap_or_else(|| panic!("{code}: {key} on screen"));
            assert_eq!(field["t"], "text", "{code}: {key}");
        }
    }

    /// Every visible box with a binding, with its page type and whole flag
    /// (fields and schedule cells).
    fn bound_page_types(code: &str) -> Vec<(String, String, bool)> {
        let def = AgentFormKind::from_code(code).unwrap().definition();
        let form = schema_entry(code).unwrap();
        let mut out = Vec::new();
        let items = form["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|part| part["items"].as_array().into_iter().flatten());
        for item in items {
            for field in item["f"].as_array().into_iter().flatten() {
                out.push((
                    field["k"].as_str().unwrap_or("").to_string(),
                    field["t"].as_str().unwrap_or("").to_string(),
                    field["w"].as_bool().unwrap_or(false),
                ));
            }
            let cols = item["cols"].as_array();
            for row in item["keys"].as_array().into_iter().flatten() {
                for (c, key) in row.as_array().into_iter().flatten().enumerate() {
                    let col = cols.and_then(|cols| cols.get(c));
                    out.push((
                        key.as_str().unwrap_or("").to_string(),
                        col.and_then(|col| col["t"].as_str())
                            .unwrap_or("")
                            .to_string(),
                        col.and_then(|col| col["w"].as_bool()).unwrap_or(false),
                    ));
                }
            }
        }
        out.retain(|(key, t, _)| t != "hidden" && def.bindings.contains_key(key));
        out
    }

    /// Rule 7: only an amount looks like money. Every form: a text binding is
    /// never money, an amount binding is a peso box unless it holds a count
    /// (a decimal number box: the digits-only `int` mask would drop a typed
    /// decimal point and store a hundred times what was typed) or a tax rate
    /// (a percent box), and a peso box over a whole-number binding shows no
    /// centavos. The counts, rates and amounts the review named are checked
    /// against a hand list, not the rule.
    #[test]
    fn only_an_amount_binding_looks_like_money_on_every_form() {
        let (mut amounts, mut wholes) = (0, 0);
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let def = kind.definition();
            for (key, t, whole) in bound_page_types(code) {
                match &def.bindings[&key].binding {
                    Binding::Amount { .. } => {
                        amounts += 1;
                        assert!(
                            matches!(t.as_str(), "money" | "pct" | "num"),
                            "{code}: {key} is an amount drawn as {t}"
                        );
                        assert!(!whole, "{code}: {key} takes centavos");
                    }
                    Binding::Text { .. } => assert_ne!(t, "money", "{code}: {key} is text"),
                    Binding::Whole { .. } => {
                        if t == "money" {
                            wholes += 1;
                        }
                        assert_eq!(whole, t == "money", "{code}: {key} ({t})");
                    }
                    Binding::Choice { .. } => assert_ne!(t, "money", "{code}: {key}"),
                }
            }
        }
        assert!(amounts > 2500, "{amounts} amount boxes");
        assert!(wholes > 200, "{wholes} whole-peso boxes");
        // The ones the review found, each way (fields and schedule cells).
        for (code, key, t) in [
            // Peso amounts the schema drew as text.
            ("1606", "frm1606:txtInterest", "money"),
            ("1606", "frm1606:txtInstallment", "money"),
            ("1706", "frm1706:txtInterest", "money"),
            ("1706", "frm1706:txtInstallment", "money"),
            // Text the schema drew as money.
            ("1701", "frm1701:txtPg1I14ForeignTaxNumber", "text"),
            ("1701A", "frm1701A:txtForeignTaxNumber", "text"),
            ("1701MS", "frm1701MS:txtTaxpayerNo14a", "text"),
            ("1701MS", "frm1701MS:txtTaxpayerNo15a", "text"),
            ("1800", "frm1800v2018:TaxTreaty", "text"),
            ("1801", "frm1801v2018taxkNum", "text"),
            ("2200T", "frm2200Tv2020:taxNum", "text"),
            ("2200A", "frm2200Av2020:paymentOther", "text"),
            ("1702RT", "frm1702RT:txtPg1Pt3I23DebitMemoC2", "text"),
            ("1707", "frm1707:txtPg2P4Sch1I4NumInstallments", "text"),
            // Counts: plain numbers.
            ("0605", "frm0605:txtNumOfInstallment", "int"),
            ("1702EX", "frm1702EX:txtPg1P2I23NumOfAttachments", "int"),
            ("1606", "frm1606:txtTotalN", "num"),
            ("1706", "frm1706:txtTotalN", "num"),
            ("1707", "frm1707:txtPg2P4Sch2NoOfShares2", "num"),
            ("1707", "frm1707:txtPg2Pt4S2_1Col2", "num"),
            ("1707", "frm1707:txtPg2Pt4S2_10Col2", "num"),
            ("2552", "frm2552:txtPg2Pt5Sch1NumShares1", "num"),
            ("2200M", "frm2200M:txtSched1_VOMRITaxableA1", "num"),
            ("2200M", "frm2200M:txtSched1_VOMRIExemptB1", "num"),
            ("2200S", "frm2200S:txtVolumeRemovals0", "num"),
            // Tax rates: percent.
            ("1702RT", "frm1702RT:Pg2Pt4I40IncomeTaxRate", "pct"),
            ("1702EX", "frm1702EX:txtPg2Pt4I40TaxRate", "pct"),
            ("1600PT", "frm1600PT:Pg2Sc1TaxRate1", "pct"),
            ("1600VT", "frm1600VT:Pg2Sc1TaxRate1", "pct"),
            ("1601FQ", "txtRate0", "pct"),
            ("1602Q", "frm1602Q:txtSched2TaxRate1", "pct"),
            ("1602Q", "frm1602Q:txtSched3TaxRate1", "pct"),
            ("2552", "frm2552:txtPg2Pt5Sch2TaxRate1", "pct"),
            // Rates in pesos stay pesos: specific excise per unit, an
            // exchange rate.
            ("2200M", "frm2200M:txtSched1_ImportedTaxRate9", "money"),
            (
                "2200M",
                "frm2200M:txtSched1_LocallyExtractedTaxRateE13",
                "money",
            ),
            // Rows 1-25 print their rate (PR 11 does not draw those
            // boxes); the Others row's is typed.
            ("2200P", "frm2200P:txtSched1ApplicableRate26", "money"),
            ("1602Q", "frm1602Q:txtSched1Rate13", "money"),
            // Zero-rated sales are an amount.
            ("2550Q", "frm2550qv2024:zeroRatedSales", "money"),
        ] {
            let found = bound_page_types(code)
                .into_iter()
                .find(|(k, _, _)| k == key)
                .unwrap_or_else(|| panic!("{code}: {key} on screen"));
            assert_eq!(found.1, t, "{code}: {key}");
        }
    }

    /// Rule 4, host side: a text binding that keeps a whole date is a date
    /// box on the page (the binding data is the oracle), and every date box
    /// a return leaves open takes the MM/DD/YYYY the page sends for
    /// "12102020", "12-10-2020" or "12/10/2020" and keeps it in the form's own
    /// format. Date boxes locked for another reason are pinned with it.
    #[test]
    fn every_open_date_box_takes_a_typed_date_on_every_form() {
        use bir_core::forms::agent::DateFormat;
        setup();
        // Dates whose binding carries no date format, read off the printed
        // sheets by hand: each is a date box.
        for (code, key) in [
            ("2200T", "frm2200Tv2020:cashDate"),
            ("2200T", "frm2200Tv2020:checkDate"),
            ("2200T", "frm2200Tv2020:taxDate"),
            ("2200T", "frm2200Tv2020:othersDate"),
            ("1702MX", "frm1702MX:txtPg2Pt4I35CA"),
            ("1702MX", "frm1702MX:txtPg2Pt4I35CC"),
            ("1702MX", "frm1702MX:txtPg2Pt4I36CA"),
            ("1702MX", "frm1702MX:txtPg2Pt4I36CC"),
            ("2550Q", "frm2550qv2024:RtnPeriodFromNo4"),
            ("2550Q", "frm2550qv2024:RtnPeriodToNo4"),
        ] {
            let t = screen_types(code)
                .into_iter()
                .find(|(k, _)| k == key)
                .unwrap_or_else(|| panic!("{code}: {key} on screen"))
                .1;
            assert_eq!(t, "date", "{code}: {key}");
        }
        let mut locked = Vec::new();
        let (mut typed, mut refused) = (0, 0);
        // 2000's Schedule 2-4 dates, closed until item 13 opens their
        // schedule (PR 4, rows_dst_pt_vat.rs): each is typed once it is open
        // (form_2000_schedule_dates_take_typed_dates_once_item_13_opens_them).
        let mut closed = Vec::new();
        // PR 7: date boxes the annual individual returns' spouse gate
        // refuses on a fresh return (no joint return yet), each by hand.
        let mut gated = Vec::new();
        let mut closed_2552: Vec<String> = Vec::new();
        // Split month/day/year groups — the plain split items and the
        // `one_date` items alike — take each part on the blank draft a new
        // return opens with, judged as the one date they print (B1: 0605's
        // Items 4 and 7 bind whole numbers into `Option` dates that start
        // null, which the generic path write cannot create). Most groups
        // are locked on the blank seed (period- or profile-derived), so
        // the count is small; every group attempted must land or be a
        // named exception below.
        let mut split_typed = 0;
        let mut split_0605 = 0;
        let mut split_seen = 0;
        // Open split groups another answer keeps shut: every refused part
        // carries its gate's reason (a module gate's sentence or the
        // corpus condition's "Needs ..." tag, B16), so the group is gated,
        // not a gap.
        let mut split_gated = 0;
        let mut split_refused: Vec<String> = Vec::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let def = kind.definition();
            for (key, t, _) in bound_page_types(code) {
                if let Binding::Text {
                    date: Some(DateFormat::Mdy | DateFormat::Iso),
                    part: None,
                    ..
                } = &def.bindings[&key].binding
                {
                    assert_eq!(t, "date", "{code}: {key} keeps a whole date");
                }
            }
            let opened = open(code, page_period_of(code));
            for (key, t) in screen_types(code) {
                if t != "date" {
                    continue;
                }
                if let Some(reason) = opened["locks"][&key].as_str() {
                    locked.push(format!("{code} {key}: {reason}"));
                    continue;
                }
                let filled = fill(code, &opened["draft"], json!({ &key: "12/10/2020" }));
                if let Some(reason) = filled["rejected"][&key]
                    .as_str()
                    .filter(|reason| rows_annual_individual::is_gate_refusal(code, reason))
                {
                    gated.push(format!("{code} {key}: {reason}"));
                    continue;
                }
                if let Some(reason) = filled["rejected"][&key].as_str() {
                    if code == "2000"
                        && (2..=4).any(|n| reason == rows_dst_pt_vat::dst_schedule_closed(n))
                    {
                        closed.push(key.clone());
                        continue;
                    }
                    // 2552's Part V dates wait for item 11 to pick their
                    // schedule (catalogs.rs inactive_schedule); PR 9 draws
                    // row 5's too: asserted exactly below.
                    if code == "2552" && reason.starts_with("Item 11 (Kind of Transaction)") {
                        closed_2552.push(key.clone());
                        continue;
                    }
                    // Refused by its form's own rule (a later schedule row
                    // before the first, a schedule another answer turns
                    // off), never for the date.
                    assert!(!reason.contains("date"), "{code}: {key}: {reason}");
                    refused += 1;
                    continue;
                }
                let shown = filled["values"][&key].as_str().unwrap_or("");
                if shown != "12/10/2020" {
                    // Taken, then cleared by the form's own computation.
                    locked.push(format!("{code} {key}: cleared to {shown:?}"));
                    continue;
                }
                typed += 1;
            }
            // The part bindings that share a path (Text date parts) or a
            // parent object (0605's whole-number parts into /due_date,
            // /return_period): one group per draft date.
            let mut groups: std::collections::BTreeMap<String, [Option<&str>; 3]> =
                std::collections::BTreeMap::new();
            for (key, bound) in &def.bindings {
                let (group, slot) = match &bound.binding {
                    Binding::Text {
                        path,
                        date: Some(_),
                        part: Some(part),
                        ..
                    } => {
                        let slot = match part {
                            bir_core::forms::agent::DatePart::Month => 0,
                            bir_core::forms::agent::DatePart::Day => 1,
                            bir_core::forms::agent::DatePart::Year => 2,
                        };
                        (path.clone(), slot)
                    }
                    Binding::Whole { path, .. } => {
                        let Some((parent, leaf)) = path.rsplit_once('/') else {
                            continue;
                        };
                        // Only date-ish parents: /due_date, /return_period.
                        if !(parent.contains("date") || parent.contains("period")) {
                            continue;
                        }
                        let slot = match leaf {
                            "month" => 0,
                            "day" => 1,
                            "year" => 2,
                            _ => continue,
                        };
                        (parent.to_string(), slot)
                    }
                    _ => continue,
                };
                groups.entry(group).or_default()[slot] = Some(key.as_str());
            }
            for (_group, slots) in groups {
                let (Some(month), Some(day), Some(year)) = (slots[0], slots[1], slots[2]) else {
                    continue;
                };
                let keys = [month, day, year];
                if keys
                    .iter()
                    .any(|key| opened["locks"][*key].as_str().is_some())
                {
                    continue;
                }
                split_seen += 1;
                let mut edits = Map::new();
                for (key, value) in [(month, "07"), (day, "19"), (year, "2031")] {
                    edits.insert(key.to_string(), json!(value));
                }
                let filled = fill(code, &opened["draft"], Value::Object(edits));
                let is_gate = |reason: &str| {
                    reason.starts_with("Needs ")
                        || rows_annual_individual::is_gate_refusal(code, reason)
                };
                for key in keys {
                    if let Some(reason) = filled["rejected"][key].as_str()
                        && !is_gate(reason)
                    {
                        split_refused.push(format!("{code} {key}: {reason}"));
                    }
                }
                let landed = keys.iter().all(|key| {
                    filled["rejected"][*key].as_str().is_none()
                        && !filled["values"][*key].as_str().unwrap_or("").is_empty()
                });
                // Every refused part gated (and at least one was): the
                // group is shut by another answer, not broken.
                let gated = !landed
                    && keys.iter().any(|key| filled["rejected"][*key].is_string())
                    && keys
                        .iter()
                        .all(|key| filled["rejected"][*key].as_str().is_none_or(is_gate));
                if landed {
                    split_typed += 1;
                    if code == "0605" {
                        split_0605 += 1;
                    }
                } else if gated {
                    split_gated += 1;
                } else {
                    split_refused.push(format!(
                        "{code} {month}/{day}/{year}: parts did not land: {:?}",
                        filled["rejected"]
                    ));
                }
            }
        }
        assert!(typed > 90, "{typed} date boxes typed");
        assert!(
            refused < 150,
            "{refused} date boxes refused for another rule"
        );
        closed.sort();
        let mut schedule_dates: Vec<String> = (0..3)
            .flat_map(|row| {
                [
                    format!("frm2000:sched2:txtPaymentDate{row}"),
                    format!("frm2000:sched3:txtPaymentDate{row}"),
                    format!("frm2000:sched4:txtRemittanceDate{row}"),
                ]
            })
            .collect();
        schedule_dates.sort();
        assert_eq!(closed, schedule_dates);
        // Every 2552 Part V date box drawn, and only those, waits for item
        // 11 on a return that has not answered it.
        let mut part_v_dates: Vec<String> = screen_types("2552")
            .into_iter()
            .filter(|(key, t)| t == "date" && key.starts_with("frm2552:txtPg2Pt5Sch"))
            .map(|(key, _)| key)
            .collect();
        part_v_dates.sort();
        closed_2552.sort();
        assert!(closed_2552.contains(&"frm2552:txtPg2Pt5Sch3Date5".to_string()));
        assert_eq!(closed_2552, part_v_dates);
        let mut expected: Vec<&str> = DATE_BOXES_LOCKED_FOR_OTHER_REASONS.to_vec();
        expected.sort_unstable();
        locked.sort();
        assert_eq!(locked, expected, "{locked:#?}");
        // 1701MS item 16B, the spouse's effectivity dates: bound now (PR 7,
        // the probe's joint special-rate sample), and closed until the
        // return is joint (Items 4 and 5).
        gated.sort();
        let joint_first = "Column B of Part I is for a joint return: choose Married at item 4 and Jointly at item 5 first.";
        assert_eq!(
            gated,
            vec![
                format!("1701MS frm1701MS:txtTaxpayerNo16b1: {joint_first}"),
                format!("1701MS frm1701MS:txtTaxpayerNo16b: {joint_first}"),
            ]
        );
        assert_eq!(
            split_typed + split_gated,
            split_seen,
            "every open split-date group lands or is gated"
        );
        // 0605's two Items are the ones this guards: both must be exercised.
        assert_eq!(split_0605, 2, "0605 Items 4 and 7 typed part by part");
        // 1604C's refund date parts are gated on item 11 (B16), not a gap.
        assert!(split_gated > 0, "a gated split-date group was exercised");
        assert!(
            split_refused.is_empty(),
            "split-date parts refused on the blank seed:\n{}",
            split_refused.join("\n")
        );
    }

    /// Date boxes a return opens locked (unbound, derived, or the return's
    /// own identity) or whose typed date its form clears (a schedule another
    /// answer turns off): each for its form's group, not for rule 4. Less 2
    /// for 1701MS (PR 7): item 16B's From and To are bound now and refused
    /// with the spouse gate's words until the return is joint.
    const DATE_BOXES_LOCKED_FOR_OTHER_REASONS: &[&str] = &[
        "1701MS frm1701MS:txtTaxpayerNo16a1: Item 12 column A is Exempt or Special/Preferential Rate.",
        "1701MS frm1701MS:txtTaxpayerNo16a: Item 12 column A is Exempt or Special/Preferential Rate.",
        "1707 frm1707:txtPg2P4Sch1I8DateCollection: Item 9 transaction is Installment Sale.",
        // PR 8: 1707A's printed row 4 says the form computes it (from the
        // continuation rows), with what it waits for.
        "1707A frm1707Av2021:txtS1C1DateOfTransactionI4: computed by BIR's own formulas",
        "1707A frm1707Av2021:txtS1C1DateOfTransaction_1: cleared to \"\"",
        "1707A frm1707Av2021:txtS2C1DateOfTransactionI4: computed by BIR's own formulas",
        "1707A frm1707Av2021:txtS2C1DateOfTransaction_1: cleared to \"\"",
        "2000OT frm2000OT:txtTransactionDate: picks which return this is; reopen the form for another TIN or period",
        "2550Q frm2550qv2024:RtnPeriodFromNo4: cannot be filled here: derived by the app: changes with /return_period_from/day, /return_period_from/month, /return_period_from/year but never shows one field's value",
        "2550Q frm2550qv2024:RtnPeriodToNo4: cannot be filled here: derived by the app: changes with /return_period_to/day, /return_period_to/month, /return_period_to/year but never shows one field's value",
        // Part III Details of Payment, shown since PR 1: the official
        // program keeps these boxes closed (the bank fills them on payment).
        "2551Q frm2551Qv2018:txtDate25: cannot be filled here: not written by this app's field map for any sample draft",
        "2551Q frm2551Qv2018:txtDate26: cannot be filled here: not written by this app's field map for any sample draft",
        "2551Q frm2551Qv2018:txtDate27: cannot be filled here: not written by this app's field map for any sample draft",
        "2551Q frm2551Qv2018:txtDate28: cannot be filled here: not written by this app's field map for any sample draft",
        "2551Q txtDateExpiry: cannot be filled here: written by the app without a draft field (a constant or the period)",
        "2551Q txtDateIssue: cannot be filled here: written by the app without a draft field (a constant or the period)",
    ];

    /// Every field of a form with its schema entry (hidden ones too).
    fn schema_fields(code: &str) -> Vec<&'static Value> {
        schema_entry(code).unwrap()["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|part| part["items"].as_array().into_iter().flatten())
            .flat_map(|item| item["f"].as_array().into_iter().flatten())
            .collect()
    }

    /// What the XML carries for a pool's lines (the field map), end to end.
    fn xml_pool(kind: AgentFormKind, draft: &Value, keys: &[String]) -> String {
        let map = agent::field_map(kind, draft).unwrap();
        keys.iter()
            .map(|k| map.get(k).cloned().unwrap_or_default())
            .collect::<String>()
    }

    /// The whole address the draft holds, read by hand per form: 0619E,
    /// 0619F and 1601C join two fields, 1702RT keeps a list of lines, the
    /// rest one field.
    fn draft_address(code: &str, draft: &Value) -> String {
        let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
        match code {
            "0619E" | "0619F" | "1601C" => format!(
                "{}{}",
                s(&draft["registered_address"]),
                s(&draft["registered_address_2"])
            ),
            "1702RT" => draft["registered_address_lines"]
                .as_array()
                .into_iter()
                .flatten()
                .map(s)
                .collect(),
            _ => s(&draft["registered_address"]),
        }
    }

    fn squeezed(text: &str) -> String {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_uppercase()
    }

    /// Rule 5: a printed address that runs over stacked lines is one box on
    /// the page, read from and written to the draft, never from the field
    /// map's cut lines. The oracle is the list of two-line addresses the form
    /// review found (docs/form-findings, R5 "Two-line address") with 1702RT's
    /// three-line one; 1702MX keeps three boxes (its first line is the whole
    /// address but its print reads the list), and the review's 1701A, 1702EX
    /// and 1707 print their address through the print map's own lines, so
    /// the sheet gives their boxes no slots. 1601C prints its two lines
    /// through `derived:` keys too, and since PR 3 the sheet's slots for
    /// those keys are its two boxes' (combs.rs PRINTED_THROUGH): its two
    /// fields are one pool. The print side is
    /// `a_long_pooled_address_prints_whole_on_every_pooled_form`.
    #[test]
    fn a_printed_address_over_stacked_lines_is_one_pool() {
        setup();
        let expected: BTreeMap<&str, (Vec<&str>, Vec<u64>)> = BTreeMap::from([
            (
                "1601C",
                (
                    vec!["frm1601c:txtAddress", "frm1601c:txtAddress2"],
                    vec![40, 31],
                ),
            ),
            (
                "0619E",
                (
                    vec!["frm0619E:txtAddress", "frm0619E:txtAddress2"],
                    vec![40, 31],
                ),
            ),
            (
                "0619F",
                (
                    vec!["frm0619F:txtAddress", "frm0619F:txtAddress2"],
                    vec![40, 31],
                ),
            ),
            (
                "1600PT",
                (
                    vec![
                        "frm1600PT:txtPg1Pt1I8RegisteredAddress",
                        "frm1600PT:txtPg1Pt1I8RegisteredAddress2",
                    ],
                    vec![40, 31],
                ),
            ),
            (
                "1600VT",
                (
                    vec![
                        "frm1600VT:txtPg1Pt1I8RegisteredAddress",
                        "frm1600VT:txtPg1Pt1I8RegisteredAddress2",
                    ],
                    vec![40, 31],
                ),
            ),
            (
                "1701",
                (
                    vec!["frm1701:txtPg1I9Address", "frm1701:txtPg1I9Address2"],
                    vec![40, 31],
                ),
            ),
            // PR 7 (R5.2): 1701A's item 9, printed over the derived:
            // address_line1/2 combs (rows_annual_individual.rs
            // DERIVED_POOLS).
            (
                "1701A",
                (
                    vec!["frm1701A:txtAddress", "frm1701A:txtAddress2"],
                    vec![40, 31],
                ),
            ),
            (
                "1702RT",
                (
                    vec![
                        "frm1702RT:txtPg1Pt1I9Address1",
                        "frm1702RT:txtPg1Pt1I9Address2",
                        "frm1702RT:txtPg1Pt1I9Address3",
                    ],
                    vec![38, 38, 30],
                ),
            ),
            (
                "2200C",
                (
                    vec![
                        "frm2200C:txtPg1Pt1I8RegisteredAddress",
                        "frm2200C:txtPg1Pt1I8RegisteredAddress2",
                    ],
                    vec![40, 31],
                ),
            ),
            (
                "2200M",
                (
                    vec![
                        "frm2200M:txtPg1Pt1I7RegisteredAddress",
                        "frm2200M:txtPg1Pt1I7RegisteredAddress2",
                    ],
                    vec![40, 31],
                ),
            ),
            (
                "2200P",
                (
                    vec![
                        "frm2200P:txtPg1Pt1I7RegisteredAddress",
                        "frm2200P:txtPg1Pt1I7RegisteredAddress2",
                    ],
                    vec![40, 31],
                ),
            ),
            (
                "2552",
                (
                    vec![
                        "frm2552:txtPg1Pt1I7RegisteredAddress",
                        "frm2552:txtPg1Pt1I7RegisteredAddress2",
                    ],
                    vec![40, 31],
                ),
            ),
        ]);
        // 158 characters: a word runs across characters 40, 80, 100 and 127,
        // where the field maps cut their lines.
        let long = "UNIT 1203 TWELFTH FLOOR THE CURVE BUILDING THIRTYSECOND STREET CORNER THIRD AVENUE BONIFACIO GLOBALCITY TAGUIG CITY METRO MANILA PHILIPPINES 1634 ANNEX BLDG";
        let mut found = BTreeMap::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let def = kind.definition();
            for field in schema_fields(code) {
                // Email is always a plain field; amounts and dates have no slots.
                if !matches!(
                    field["t"].as_str(),
                    Some("text" | "phone" | "int" | "hidden")
                ) {
                    assert!(field["slots"].is_null(), "{code}: {} has slots", field["k"]);
                }
            }
            for (head, pool) in combs::pools(code) {
                let keys = pool.keys.clone();
                // The later lines are part of the pool, not boxes of their own.
                for key in &keys[1..] {
                    let line = schema_fields(code)
                        .into_iter()
                        .find(|f| f["k"] == key.as_str())
                        .unwrap();
                    assert_eq!(line["t"], "hidden", "{code}: {key}");
                    assert_eq!(line["pooled"], head.as_str(), "{code}: {key}");
                }
                // It writes the first line alone, or every line of one list.
                let bound: Vec<String> = keys
                    .iter()
                    .filter(|k| {
                        matches!(
                            def.bindings.get(*k).map(|b| &b.binding),
                            Some(Binding::Text { .. })
                        )
                    })
                    .cloned()
                    .collect();
                assert!(
                    pool.write == [head.clone()] || pool.write == keys,
                    "{code}: {:?}",
                    pool.write
                );
                assert!(pool.write.iter().all(|k| bound.contains(k)), "{code}");
                let opened = open(code, page_period_of(code));
                let unlocked = [head.as_str()];
                // A long address comes back exactly as typed, and showing it
                // again changes nothing (no space is ever inserted).
                let filled =
                    fill_unlocked(code, &opened["draft"], json!({ &head: long }), &unlocked);
                // 1601C's two fields file 100 + 50 characters at most: the
                // 158 are refused on the box (tests::monthly::
                // form_1601c_address_lines_are_one_pool covers its pool).
                if code == "1601C" {
                    assert_eq!(
                        filled["rejected"][&head],
                        combs::TWO_FIELD_TOO_LONG,
                        "{code}"
                    );
                    // An address the two fields file: the XML carries it.
                    let fits = &long[..90];
                    let typed =
                        fill_unlocked(code, &opened["draft"], json!({ &head: fits }), &unlocked);
                    assert_eq!(typed["rejected"], json!({}), "{code}");
                    assert_eq!(
                        squeezed(&xml_pool(kind, &typed["draft"], &keys)),
                        squeezed(fits),
                        "{code}: the XML carries it"
                    );
                    found.insert(
                        code,
                        (
                            keys,
                            pool.slots.iter().map(|n| *n as u64).collect::<Vec<_>>(),
                        ),
                    );
                    continue;
                }
                assert_eq!(filled["rejected"], json!({}), "{code}");
                assert_eq!(
                    filled["pools"][&head], long,
                    "{code}: the box shows what was typed"
                );
                let again = fill_unlocked(
                    code,
                    &filled["draft"],
                    json!({ &head: filled["pools"][&head] }),
                    &unlocked,
                );
                assert_eq!(
                    again["pools"][&head], long,
                    "{code}: unchanged on the next edit"
                );
                // 1601C stamps `updated_at` on every fill: the clock moves,
                // nothing the filer typed does.
                let unstamped = |draft: &Value| {
                    let mut draft = draft.clone();
                    if let Some(object) = draft.as_object_mut() {
                        object.remove("updated_at");
                    }
                    draft
                };
                assert_eq!(
                    unstamped(&again["draft"]),
                    unstamped(&filled["draft"]),
                    "{code}: the draft does not move"
                );
                // The page value is the draft's whole address, and the XML
                // carries it (its lines cut where the field map cuts them).
                // The print is a_long_pooled_address_prints_whole_on_every_pooled_form.
                assert_eq!(
                    draft_address(code, &filled["draft"]),
                    long,
                    "{code}: the draft holds what was typed"
                );
                assert_eq!(
                    squeezed(&xml_pool(kind, &filled["draft"], &keys)),
                    squeezed(long),
                    "{code}: the XML carries it"
                );
                found.insert(
                    code,
                    (
                        keys,
                        pool.slots.iter().map(|n| *n as u64).collect::<Vec<_>>(),
                    ),
                );
            }
        }
        let found: BTreeMap<&str, (Vec<&str>, Vec<u64>)> = found
            .iter()
            .map(|(code, (keys, slots))| {
                (
                    *code,
                    (keys.iter().map(String::as_str).collect(), slots.clone()),
                )
            })
            .collect();
        assert_eq!(found, expected);
    }

    /// Upper-case address words, exactly `len` characters, single spaces.
    fn address_of(len: usize) -> String {
        const WORDS: [&str; 10] = [
            "UNIT",
            "1203",
            "TWELFTH",
            "FLOOR",
            "CURVE",
            "BUILDING",
            "BONIFACIO",
            "TAGUIG",
            "METRO",
            "MANILA",
        ];
        let mut text = String::new();
        for word in WORDS.iter().cycle() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(word);
            if text.len() >= len {
                break;
            }
        }
        text.truncate(len);
        if text.ends_with(' ') {
            text.pop();
            text.push('X');
        }
        text
    }

    /// The print cell (first `html_id`) of each writer key, read from the
    /// sheet's writer-cells.json.
    fn print_cells_of(slug: &str, keys: &[String]) -> Vec<String> {
        let path = format!(
            "{}/../../html-frozen/{slug}/writer-cells.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let cells: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        keys.iter()
            .map(|key| {
                cells["joins"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|join| join["writer_key"] == key.as_str())
                    .and_then(|join| join["html_id"].as_str())
                    .unwrap_or_else(|| panic!("{slug}: {key} prints in a cell"))
                    .to_string()
            })
            .collect()
    }

    /// A sheet cell's printed width (pt), read from its `<div id>` style.
    fn cell_width(slug: &str, cell: &str) -> f64 {
        let path = format!(
            "{}/../../html-frozen/{slug}/index.html",
            env!("CARGO_MANIFEST_DIR")
        );
        let html = std::fs::read_to_string(path).unwrap();
        let at = html.find(&format!("<div id=\"{cell}\"")).unwrap();
        let tag = &html[at..at + html[at..].find('>').unwrap()];
        tag.split(";width:")
            .nth(1)
            .unwrap()
            .split("pt")
            .next()
            .unwrap()
            .parse()
            .unwrap()
    }

    /// A sheet's HTML without its `<template>` contents: the band rows kept
    /// for cloning are never drawn, so their cells are not the sheet's.
    fn drawn_html(html: &str) -> String {
        let mut out = String::with_capacity(html.len());
        let mut rest = html;
        while let Some(open) = rest.find("<template") {
            out.push_str(&rest[..open]);
            match rest[open..].find("</template>") {
                Some(close) => rest = &rest[open + close + "</template>".len()..],
                None => return out,
            }
        }
        out.push_str(rest);
        out
    }

    /// The `id` attribute of a `<div` tag's attributes (`tag` follows
    /// `"<div "`): the attribute named `id` itself, not `data-cell-id`.
    fn div_id(tag: &str) -> Option<&str> {
        let at = if tag.starts_with("id=\"") {
            4
        } else {
            tag.find(" id=\"")? + 5
        };
        Some(&tag[at..at + tag[at..].find('"')?])
    }

    /// Every comb cell of a filled sheet, page by page in cell order, as it
    /// prints (`printed_cell`): its boxes, or the plain line over them.
    fn printed_cells_in_order(slug: &str, document: &str) -> String {
        let path = format!(
            "{}/../../html-frozen/{slug}/index.html",
            env!("CARGO_MANIFEST_DIR")
        );
        let html = drawn_html(&std::fs::read_to_string(path).unwrap());
        let mut cells: Vec<(u32, u32, String)> = html
            .split("<div ")
            .skip(1)
            .filter_map(|rest| {
                let tag = &rest[..rest.find('>')?];
                let id = div_id(tag)?;
                if !tag.contains("data-field-kind=\"comb\"") {
                    return None;
                }
                let (page, cell) = id.strip_prefix('p')?.split_once('c')?;
                Some((page.parse().ok()?, cell.parse().ok()?, id.to_string()))
            })
            .collect();
        cells.sort();
        let printed = bir_print::frozen_html::printed_cells(document);
        cells
            .iter()
            .map(|(_, _, id)| printed.get(id).map(|(text, _)| text.as_str()).unwrap_or(""))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// A sheet's comb cells and their boxes, read from its HTML.
    fn comb_slots(slug: &str) -> BTreeMap<String, usize> {
        let path = format!(
            "{}/../../html-frozen/{slug}/index.html",
            env!("CARGO_MANIFEST_DIR")
        );
        let html = drawn_html(&std::fs::read_to_string(path).unwrap());
        html.split("<div ")
            .skip(1)
            .filter_map(|rest| {
                let tag = &rest[..rest.find('>')?];
                if !tag.contains("data-field-kind=\"comb\"") {
                    return None;
                }
                let id = div_id(tag)?;
                let at = tag.find("data-comb-slots=\"")? + "data-comb-slots=\"".len();
                let slots = tag[at..].split('"').next()?.parse().ok()?;
                Some((id.to_string(), slots))
            })
            .collect()
    }

    /// Nothing the print map carries is cut on the sheet: every text join
    /// whose value runs past its comb's boxes prints whole there (an item
    /// over stacked lines, across its lines). Returns what was cut.
    fn cut_on_the_sheet(
        slug: &str,
        fields: &BTreeMap<String, String>,
        document: &str,
    ) -> Vec<String> {
        let path = format!(
            "{}/../../html-frozen/{slug}/writer-cells.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let cells: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let slots = comb_slots(slug);
        let stacked = bir_print::frozen_html::stacked_lines(slug).unwrap();
        let mut key_of: BTreeMap<String, String> = BTreeMap::new();
        let mut cut = Vec::new();
        for join in cells["joins"].as_array().unwrap() {
            let key = join["writer_key"].as_str().unwrap();
            let ids = join["html_id"].as_str().into_iter().chain(
                join["html_ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str),
            );
            for id in ids {
                key_of.insert(id.to_string(), key.to_string());
            }
        }
        let value = |cell: &str| {
            key_of
                .get(cell)
                .and_then(|key| fields.get(key))
                .cloned()
                .unwrap_or_default()
        };
        let all = bir_print::frozen_html::printed_cells(document);
        let printed = |cell: &str| {
            all.get(cell)
                .map(|(text, _)| text.clone())
                .unwrap_or_default()
        };
        let over = |cell: &str| {
            slots
                .get(cell)
                .is_some_and(|n| value(cell).chars().count() > *n)
        };
        for lines in &stacked {
            if lines.iter().any(|cell| over(cell)) {
                let want: String = lines.iter().map(|cell| value(cell)).collect();
                let got: String = lines.iter().map(|cell| printed(cell)).collect();
                if squeezed(&got) != squeezed(&want) {
                    cut.push(format!("{lines:?}: {want:?} printed {got:?}"));
                }
            }
        }
        for cell in key_of.keys() {
            if stacked.iter().flatten().any(|c| c == cell) || !over(cell) {
                continue;
            }
            let cell_printed = printed(cell);
            let rule3_truncated = cell_printed.ends_with("...")
                && document.contains("data-overflow-warning=\"text-truncated\"");
            if !rule3_truncated && squeezed(&cell_printed) != squeezed(&value(cell)) {
                cut.push(format!(
                    "{cell}: {:?} printed {:?}",
                    value(cell),
                    cell_printed
                ));
            }
        }
        cut
    }

    /// 1702MX's registered address (Item 9, three comb lines), typed in its
    /// first box: within the first line's 38 boxes it prints there; past
    /// them the whole address prints as plain type across the three lines,
    /// at most 9 pt and shrunk only when needed. Nothing is lost.
    #[test]
    fn a_long_1702mx_address_prints_whole_over_its_lines() {
        setup();
        let (code, key, slug) = (
            "1702MX",
            "frm1702MX:txtPg1Pt1I10RegisteredAddress",
            "1702mx-2018c",
        );
        let kind = kind_of(code).unwrap();
        let lines = ["p1c40", "p1c41", "p1c42"];
        let opened = open(code, 0);
        // The page takes at most `longest` characters; a longer address
        // (one stored before, or imported) is written to the draft directly.
        let longest = field_length(code, key).map_or(120, |m| m as usize);
        for len in [30, longest, 200, 400] {
            let text = address_of(len);
            let draft = if len <= longest {
                let filled = fill_unlocked(code, &opened["draft"], json!({ key: text }), &[key]);
                assert_eq!(filled["rejected"], json!({}), "{len}");
                filled["draft"].clone()
            } else {
                let mut draft = opened["draft"].clone();
                draft["registered_address"] = json!(text);
                draft
            };
            let (fields, _, _) = with_database(|db| print_map(db, kind, &draft)).unwrap();
            let document = bir_print::frozen_html::filled_document(slug, &fields).unwrap();
            let printed = bir_print::frozen_html::printed_cells(&document);
            let parts: Vec<&(String, Option<f64>)> =
                lines.iter().map(|cell| &printed[*cell]).collect();
            if len <= 38 {
                assert_eq!(parts[0].0.trim_end(), text, "in the first line's boxes");
                assert!(parts.iter().all(|(_, size)| size.is_none()));
                continue;
            }
            if len <= 38 + 38 + 30 {
                // Within the item's boxes: split over its lines.
                let boxed: String = parts.iter().map(|(t, _)| t.as_str()).collect();
                assert_eq!(
                    squeezed(&boxed),
                    squeezed(&text),
                    "{len}: over the lines' boxes"
                );
                assert!(parts.iter().all(|(_, size)| size.is_none()), "{len}");
                assert!(!parts[1].0.trim().is_empty(), "{len}: the second line used");
                continue;
            }
            let whole: Vec<String> = parts
                .iter()
                .map(|(t, _)| t.replace("&#10;", " ").replace('\n', " "))
                .collect();
            assert_eq!(whole.join(" "), text, "{len}: the whole address, in order");
            let sizes: Vec<f64> = parts.iter().map(|(_, size)| size.unwrap()).collect();
            assert!(sizes.iter().all(|s| *s >= 7.5 && *s <= 9.0));
            let room: f64 = lines
                .iter()
                .map(|cell| (cell_width(slug, cell) - 2.0) / (0.58 * 9.0))
                .sum();
            assert_eq!(
                sizes.iter().any(|s| *s < 9.0) || parts.iter().any(|(t, _)| t.contains('\n')),
                len as f64 > room,
                "{len}: shrunk or wrapped only when needed"
            );
        }
    }

    /// The boxes the form review found growing text printed into fixed
    /// character boxes, or taking more characters than the boxes hold
    /// (docs/form-findings R5 "print in fixed char boxes" and "accept more
    /// characters than their printed boxes"), as the review listed them.
    /// Each is typed as long as the page takes it (with the answers that
    /// put it on the return), saved through the draft and printed through
    /// the form's own print map: since rules page question 4 (decided
    /// 2026-10-17) the whole text prints, in its boxes while it fits and as
    /// plain type over them past that, and nothing else the map carries is
    /// cut either (the later pages' repeats of a name included). The boxes
    /// the page never types say what prints them instead.
    #[test]
    fn every_reviewed_long_box_prints_whole_past_its_boxes() {
        setup();
        let reviewed: &[(&str, &[&str])] = &[
            (
                "0619E",
                &[
                    "frm0619E:txtTaxpayerName",
                    "frm0619E:txtAddress",
                    "frm0619E:txtAddress2",
                    "txtEmail",
                ],
            ),
            (
                "0619F",
                &[
                    "frm0619F:txtTaxpayerName",
                    "frm0619F:txtAddress",
                    "frm0619F:txtAddress2",
                    "txtEmail",
                ],
            ),
            (
                "1600PT",
                &[
                    "frm1600PT:txtPg1Pt1I7WithholdingAgentsName",
                    "frm1600PT:txtPg1Pt1I8RegisteredAddress",
                    "frm1600PT:txtPg1Pt1I8RegisteredAddress2",
                    "frm1600PT:txtPg1Pt1I11Email",
                    "frm1600PT:txtPg1Pt1I12TaxReliefSpec",
                    "frm1600PT:txtPg2RegisteredName",
                ],
            ),
            (
                "1600VT",
                &[
                    "frm1600VT:txtPg1Pt1I7WithholdingAgentsName",
                    "frm1600VT:txtPg1Pt1I8RegisteredAddress",
                    "frm1600VT:txtPg1Pt1I8RegisteredAddress2",
                    "frm1600VT:txtPg1Pt1I11Email",
                    "frm1600VT:txtPg1Pt1I12TaxReliefSpec",
                    "frm1600VT:txtPg2RegisteredName",
                ],
            ),
            (
                "1601C",
                &[
                    "frm1601c:txtTaxpayerName",
                    "txtEmail",
                    "frm1601c:txtParticular40",
                    "frm1601c:txtPg2TaxpayerName",
                ],
            ),
            ("1601EQ", &["frm1601EQ:txtTaxpayerName", "txtEmail"]),
            (
                "1601FQ",
                &[
                    "frm1601FQ:txtTaxpayerName",
                    "txtEmail",
                    "frm1601FQ:txtPg2TaxpayerName",
                ],
            ),
            (
                "1602Q",
                &[
                    "frm1602Q:txtTaxpayerName",
                    "txtEmail",
                    "frm1602Q:txtPage2Agent",
                    "frm1602Q:txtPage3Agent",
                ],
            ),
            (
                "1603Q",
                &[
                    "frm1603Q:txtTaxpayerName",
                    "txtEmail",
                    "frm1603Q:txtPg2TaxpayerName",
                ],
            ),
            ("1604C", &["frm1604c:registeredName", "txtEmail"]),
            (
                "1604E",
                &[
                    "frm1604e:txtWthhldngAgntsNme",
                    "txtEmail",
                    "frm1604e:txtPg2TaxpayerName",
                ],
            ),
            (
                "1604F",
                &[
                    "frm1604f:registeredName",
                    "frm1604f:email",
                    "frm1604f:txtPg2TaxpayerName",
                ],
            ),
            (
                "1700",
                &[
                    "frm1700:txtPg1I7TaxpayerName",
                    "frm1700:txtPg1I10Email",
                    "frm1700:txtPg1I21SpouseName",
                ],
            ),
            (
                "1701",
                &[
                    "frm1701:txtPg1I8TaxpayerName",
                    "frm1701:txtPg1I9Address",
                    "frm1701:txtPg1I9Address2",
                    "txtEmail",
                    "frm1701:txtPg2TaxpayerName",
                    "frm1701:txtPg2I5SpouseName",
                    "frm1701:txtPg3TaxpayerName",
                    "frm1701:txtPg3IShed3_27A",
                    "frm1701:txtPg3IShed3_27B",
                    "frm1701:txtPg3IShed5_1Desc",
                    "frm1701:txtPg3IShed5_2Desc",
                    "frm1701:txtPg3IShed5_4Desc",
                ],
            ),
            (
                "1701A",
                &[
                    "frm1701A:txtTaxpayerName",
                    "txtEmail",
                    "frm1701A:txtPg2TaxpayerName",
                    "frm1701A:txtSpouseName",
                ],
            ),
            (
                "1701Q",
                &[
                    "frm1701q:txtTaxpayerName",
                    "frm1701q:txtAddress",
                    "txtEmail",
                    "frm1701q:txtSpouseName",
                ],
            ),
            (
                "1702EX",
                &[
                    "frm1702EX:txtPg1Pt1I12Email",
                    "frm1702EX:txtPg2RegisteredName",
                    "frm1702EX:txtPg3RegisteredName",
                    "frm1702EX:txtPg3Pt6S2I1Description",
                    "frm1702EX:txtPg3Pt6S2I2Description",
                    "frm1702EX:txtPg3Pt6S2I3Description",
                    "frm1702EX:txtPg3Pt6S2I4Description",
                    "frm1702EX:txtPg3Pt6S3I2NonDeductExpenseOtherIncomeDesc",
                    "frm1702EX:txtPg3Pt6S3I3NonDeductExpenseOtherIncomeDesc",
                    "frm1702EX:txtPg3Pt6S3I5NonTaxIncomeAndIncomeSubjectToFinTaxDesc",
                    "frm1702EX:txtPg3Pt6S3I6NonTaxIncomeAndIncomeSubjectToFinTaxDesc",
                    "frm1702EX:txtPg3Pt6S3I7SpecialDeductDesc",
                    "frm1702EX:txtPg3Pt6S3I8SpecialDeductDesc",
                ],
            ),
            (
                "1702MX",
                &[
                    "frm1702MX:txtPg1Pt1I9RegisteredName",
                    "frm1702MX:txtPg1Pt1I9RegisteredName2",
                    "frm1702MX:txtPg1Pt1I9RegisteredName3",
                    "frm1702MX:txtPg1Pt1I10RegisteredAddress",
                    "frm1702MX:txtPg1Pt1I10RegisteredAddress2",
                    "frm1702MX:txtPg1Pt1I10RegisteredAddress3",
                    "frm1702MX:txtPg1Pt1I12Email",
                    "frm1702MX:txtPg2RegisteredName",
                    "frm1702MX:txtPg3RegisteredName",
                    "frm1702MX:txtPg4RegisteredName",
                ],
            ),
            (
                "1702Q",
                &[
                    "txtEmail",
                    "frm1702q:txtPg2TaxpayerName",
                    "frm1702q:Sched4:txtOthrTxCrdts0",
                    "frm1702q:Sched4:txtOthrTxCrdts1",
                ],
            ),
            (
                "1702RT",
                &[
                    "frm1702RT:txtPg1Pt1I8Name1",
                    "frm1702RT:txtPg1Pt1I8Name2",
                    "frm1702RT:txtPg1Pt1I8Name3",
                    "frm1702RT:txtPg1Pt1I9Address1",
                    "frm1702RT:txtPg1Pt1I9Address2",
                    "frm1702RT:txtPg1Pt1I9Address3",
                    "frm1702RT:txtPg1Pt1I12Email",
                    "frm1702RT:txtPg1Pt3I26Others",
                    "frm1702RT:txtPg2RegisteredName",
                    "frm1702RT:txtPg2Pt4I53C1",
                    "frm1702RT:txtPg2Pt4I53C2",
                    "frm1702RT:txtPg2Pt4I54C1",
                    "frm1702RT:txtPg2Pt4I54C2",
                ],
            ),
            ("1706", &["frm1706:txtOthers21"]),
            (
                "1707",
                &[
                    "frm1707:txtPg2P4Sch2NameOfCorpStock1",
                    "frm1707:txtPg2P4Sch2NameOfCorpStock2",
                    "frm1707:txtPg2P4Sch2NameOfCorpStock3",
                    "frm1707:txtPg2P4Sch2NameOfCorpStock4",
                    "frm1707:txtPg2P4Sch3Particulars1",
                    "frm1707:txtPg2P4Sch3Particulars2",
                    "frm1707:txtPg2P4Sch3Particulars3",
                    "frm1707:txtPg2P4Sch3Particulars4",
                    "frm1707:txtPg2RegisteredName",
                ],
            ),
            (
                "1707A",
                &[
                    "frm1707Av2021:txtI8RegisteredName",
                    "frm1707Av2021:txtI8RegisteredNameP2",
                ],
            ),
            (
                "1800",
                &[
                    "frm1800v2018:txtDonorName",
                    "frm1800v2018:txtRegAddress",
                    "frm1800v2018:txtResAddress",
                    "frm1800v2018:txtEmail",
                    "frm1800v2018:txtPg2TaxpayerName",
                ],
            ),
            (
                "1801",
                &[
                    "frm1801v2018:registeredName_1",
                    "frm1801v2018:registeredName_2",
                    "frm1801v2018:registeredAddress_1",
                    "frm1801v2018:adminName",
                    "frm1801v2018:txtEmail",
                ],
            ),
            (
                "2000",
                &[
                    "frm2000:txtTaxpayerName",
                    "frm2000:txtAddress",
                    "frm2000:txtOtherName",
                ],
            ),
            (
                "2000OT",
                &[
                    "frm2000OT:txtRDOCode",
                    "frm2000OT:txtTaxpayerName",
                    "frm2000OT:txtAddress",
                    "txtEmail",
                    "frm2000OT:txtOtherName",
                    "frm2000OT:txtRealLocation",
                    "frm2000OT:txtPg2TaxpayerName",
                ],
            ),
            (
                "2200A",
                &[
                    "frm2200Av2020:registeredName",
                    "frm2200Av2020:treatyY",
                    "frm2200Av2020:paymentOther",
                    "frm2200Av2020:othersDetails",
                ],
            ),
            (
                "2200AN",
                &[
                    "frm2200ANv2018:txtTaxpayerName",
                    "frm2200ANv2018:txtAddress",
                    "txtEmail",
                    "frm2200ANv2018:lstSpecialTax",
                    "frm2200ANv2018:MannerOfPaymentOthers",
                    "frm2200ANv2018:txtPage2Taxpayer",
                ],
            ),
            (
                "2200C",
                &[
                    "frm2200C:txtPg1Pt1I7RegisteredName",
                    "frm2200C:txtPg1Pt1I8RegisteredAddress",
                    "frm2200C:txtPg1Pt1I8RegisteredAddress2",
                    "frm2200C:txtPg1I12TaxReliefSpecify",
                    "frm2200C:txtPg1Pt2MOPOtherDesc",
                ],
            ),
            (
                "2200M",
                &[
                    "frm2200M:txtPg1Pt1I6RegisteredName",
                    "frm2200M:txtPg1Pt1I7RegisteredAddress",
                    "frm2200M:txtPg1Pt1I7RegisteredAddress2",
                    "frm2200M:txtPg1Pt1I9Email",
                    "frm2200M:txtPg1I12TaxReliefSpecify",
                    "frm2200M:txtPg1Pt2MOPOtherDesc",
                    "frm2200M:txtPg2RegisteredName",
                ],
            ),
            (
                "2200P",
                &[
                    "frm2200P:txtPg1Pt1I6RegisteredName",
                    "frm2200P:txtPg1Pt1I7RegisteredAddress",
                    "frm2200P:txtPg1Pt1I7RegisteredAddress2",
                    "frm2200P:txtPg1I12TaxReliefSpecify",
                    "frm2200P:txtPg1Pt2MOPOtherDesc",
                ],
            ),
            (
                "2200S",
                &[
                    "frm2200S:taxpayerName",
                    "txtEmail",
                    "frm2200S:txtOthMannerofPymnt",
                ],
            ),
            (
                "2200T",
                &[
                    "frm2200Tv2020:registeredName",
                    "frm2200Tv2020:txtEmail",
                    "frm2200Tv2020:othersDetails",
                    "frm2200Tv2020:registeredName_2",
                    "frm2200Tv2020:registeredName_3",
                ],
            ),
            (
                "2550Q",
                &[
                    "frm2550qv2024:taxpayerName",
                    "frm2550qv2024:taxpayerEmailAddress",
                    "frm2550qv2024:specifyInternationalTreaty",
                    "frm2550qv2024:Pg2TaxPayer",
                ],
            ),
            ("2551Q", &["frm2551Qv2018:registeredName"]),
            (
                "2552",
                &[
                    "frm2552:txtPg1Pt1I6Name",
                    "frm2552:txtPg1Pt1I7RegisteredAddress",
                    "frm2552:txtPg1Pt1I7RegisteredAddress2",
                    "frm2552:txtPg1Pt1I9Email",
                    "frm2552:txtPg1Pt1I10TaxReliefSpec",
                ],
            ),
        ];
        // The answers that put a box on the return.
        let married_1700: &[&str] = &[
            "frm1700:rdoPg1I15CivilStatusM",
            "frm1700:rdoPg1I16SpouseHasIncomeY",
            "frm1700:rdoPg1I17FilingStatusJ",
        ];
        let married_1701a: &[&str] = &[
            "frm1701A:optCivilStatus_2",
            "frm1701A:optSpouseIncome_1",
            "frm1701A:optFilingStatus_1",
        ];
        let itemized_1701: &[&str] = &[
            "frm1701:rdoPg1I21TaxRateG",
            "frm1701:rdoPg1I21AMethodDeductionI",
        ];
        let itemized_spouse_1701: &[&str] = &[
            "frm1701:rdoPg1I16CivilStatusM",
            "frm1701:rdoPg1I17SpouseIncomeYes",
            "frm1701:rdoPg1I18FilingStatusJ",
            "frm1701:rdoPg2I12TaxRateG",
            "frm1701:rdoPg2I12AMethodDeductionI",
        ];
        let answers: BTreeMap<&str, &[&str]> = BTreeMap::from([
            (
                "frm1600PT:txtPg1Pt1I12TaxReliefSpec",
                &["frm1600PT:rdoPg1I12TaxReliefYes"][..],
            ),
            (
                "frm1600VT:txtPg1Pt1I12TaxReliefSpec",
                &["frm1600VT:rdoPg1I12TaxReliefYes"][..],
            ),
            ("frm1700:txtPg1I21SpouseName", married_1700),
            // 1706 item 21's Others text waits for Schedule 2 = Others (PR 9).
            ("frm1706:txtOthers21", &["frm1706:j_id395:_5"][..]),
            ("frm1701:txtPg3IShed5_1Desc", itemized_1701),
            ("frm1701:txtPg3IShed5_2Desc", itemized_1701),
            ("frm1701:txtPg3IShed5_4Desc", itemized_spouse_1701),
            ("frm1701A:txtSpouseName", married_1701a),
            ("frm2000:txtOtherName", &["frm2000:optParty_1"][..]),
            (
                "frm2000OT:txtRealLocation",
                &["frm2000OT:rbTransNature_2"][..],
            ),
            ("frm2200Av2020:treatyY", &["frm2200Av2020:optTreaty_1"][..]),
            (
                "frm2200Av2020:paymentOther",
                &["frm2200Av2020:optPayment_3"][..],
            ),
            (
                "frm2200ANv2018:lstSpecialTax",
                &["frm2200ANv2018:OptSpecialTax1"][..],
            ),
            (
                "frm2200ANv2018:MannerOfPaymentOthers",
                &["frm2200ANv2018:MannerOfPayment3"][..],
            ),
            (
                "frm2200C:txtPg1I12TaxReliefSpecify",
                &["frm2200C:rdoPg1I12TaxReliefYes"][..],
            ),
            (
                "frm2200C:txtPg1Pt2MOPOtherDesc",
                &["frm2200C:rdoPg1Pt2MOPOther"][..],
            ),
            (
                "frm2200M:txtPg1I12TaxReliefSpecify",
                &["frm2200M:rdoPg1I12TaxReliefYes"][..],
            ),
            (
                "frm2200M:txtPg1Pt2MOPOtherDesc",
                &["frm2200M:rdoPg1Pt2MOPOther"][..],
            ),
            (
                "frm2200P:txtPg1I12TaxReliefSpecify",
                &["frm2200P:rdoPg1I12TaxReliefYes"][..],
            ),
            (
                "frm2200P:txtPg1Pt2MOPOtherDesc",
                &["frm2200P:rdoPg1Pt2MOPOther"][..],
            ),
            (
                "frm2552:txtPg1Pt1I10TaxReliefSpec",
                &["frm2552:rdoPg1I10TaxReliefYes"][..],
            ),
        ]);
        // Boxes the page does not type, and what prints them.
        let printed_from: BTreeMap<&str, &str> = BTreeMap::from([
            (
                "frm1702EX:txtPg3Pt6S2I2Description",
                "a row BIR's program keeps shut (decision P4-8): refused here; a stored draft's text still prints",
            ),
            (
                "frm1702EX:txtPg3Pt6S2I3Description",
                "a row BIR's program keeps shut (decision P4-8): refused here; a stored draft's text still prints",
            ),
            (
                "frm0619E:txtAddress2",
                "the pooled address, typed in frm0619E:txtAddress",
            ),
            (
                "frm0619F:txtAddress2",
                "the pooled address, typed in frm0619F:txtAddress",
            ),
            (
                "frm1600PT:txtPg1Pt1I8RegisteredAddress2",
                "the pooled address, typed in its first line",
            ),
            (
                "frm1600VT:txtPg1Pt1I8RegisteredAddress2",
                "the pooled address, typed in its first line",
            ),
            (
                "frm1701:txtPg1I9Address2",
                "the pooled address, typed in frm1701:txtPg1I9Address",
            ),
            (
                "frm2200C:txtPg1Pt1I8RegisteredAddress2",
                "the pooled address, typed in its first line",
            ),
            (
                "frm2200M:txtPg1Pt1I7RegisteredAddress2",
                "the pooled address, typed in its first line",
            ),
            (
                "frm2200P:txtPg1Pt1I7RegisteredAddress2",
                "the pooled address, typed in its first line",
            ),
            (
                "frm2552:txtPg1Pt1I7RegisteredAddress2",
                "the pooled address, typed in its first line",
            ),
            (
                "frm1602Q:txtPage2Agent",
                "the agent's name repeated (page 2 header)",
            ),
            (
                "frm1602Q:txtPage3Agent",
                "the agent's name repeated (page 3 header)",
            ),
            (
                "frm1601c:txtParticular40",
                "the app writes it (no draft field)",
            ),
            ("frm1701:txtPg3IShed3_27A", "an amount"),
            ("frm1701:txtPg3IShed3_27B", "an amount"),
            (
                "frm1702EX:txtPg3Pt6S2I4Description",
                "the app writes it (no draft field)",
            ),
            (
                "frm1702EX:txtPg3Pt6S3I3NonDeductExpenseOtherIncomeDesc",
                "the app writes it (no draft field)",
            ),
            (
                "frm1702EX:txtPg3Pt6S3I6NonTaxIncomeAndIncomeSubjectToFinTaxDesc",
                "the app writes it (no draft field)",
            ),
            (
                "frm1702EX:txtPg3Pt6S3I8SpecialDeductDesc",
                "the app writes it (no draft field)",
            ),
            (
                "frm1702q:Sched4:txtOthrTxCrdts0",
                "derived from the row's description and ATC",
            ),
            (
                "frm1702q:Sched4:txtOthrTxCrdts1",
                "derived from the row's description and ATC",
            ),
            ("frm1702RT:txtPg2Pt4I53C2", "a whole number"),
            (
                "frm1702RT:txtPg2Pt4I54C2",
                "derived from the item's amounts",
            ),
            // 1707 Schedules 2 and 3 row D are typed since PR 9 (rows A-D
            // open), so they print whole like rows A-C.
            (
                "frm2200S:txtOthMannerofPymnt",
                "the app writes it (no draft field)",
            ),
        ]);
        let mut whole = 0;
        for (code, keys) in reviewed {
            let kind = kind_of(code).unwrap();
            let slug = crate::bir_module::print_slug_for(code).unwrap();
            let opened = open(code, page_period_of(code));
            for key in *keys {
                let length = field_length(code, key).map_or(90, |m| m as usize).min(150);
                let text = if key.to_ascii_lowercase().contains("mail") {
                    format!("{}@example.com", "q".repeat(length.saturating_sub(12)))
                } else {
                    address_of(length).replace("UNIT", "ZQXJ")
                };
                let mut draft = opened["draft"].clone();
                // 1701Q's spouse part opens with Civil Status = Married
                // (decision 11, PR 5).
                if *code == "1701Q" && key.contains("Spouse") {
                    let married = fill(
                        code,
                        &draft,
                        json!({ rows_income_q::CIVIL_STATUS: "Married" }),
                    );
                    assert_eq!(married["rejected"], json!({}), "{code} Married");
                    draft = married["draft"].clone();
                }
                // 1701's Part IV (the spouse) is for a joint return: Married,
                // the spouse has income, joint filing (PR 7).
                if *code == "1701" && key.starts_with("frm1701:txtPg2I") {
                    for answer in [
                        "frm1701:rdoPg1I16CivilStatusM",
                        "frm1701:rdoPg1I17SpouseIncomeYes",
                        "frm1701:rdoPg1I18FilingStatusJ",
                    ] {
                        let on = fill(code, &draft, json!({ answer: "true" }));
                        assert_eq!(on["rejected"], json!({}), "{code} {answer}");
                        draft = on["draft"].clone();
                    }
                }
                for answer in answers.get(key).copied().unwrap_or_default() {
                    let on = fill(code, &draft, json!({ *answer: "true" }));
                    assert_eq!(on["rejected"], json!({}), "{code} {answer}");
                    draft = on["draft"].clone();
                }
                // A schedule row files its description with an amount and
                // a legal basis.
                let mut edits = Map::new();
                if key.contains("Shed5") {
                    let row = key.trim_end_matches("Desc");
                    edits.insert(format!("{row}Amt"), json!("1000"));
                    edits.insert(format!("{row}Legal"), json!("RA 0000"));
                }
                edits.insert(key.to_string(), json!(text));
                let unlocked: Vec<String> = edits.keys().cloned().collect();
                let unlocked: Vec<&str> = unlocked.iter().map(String::as_str).collect();
                let filled = fill_unlocked(code, &draft, Value::Object(edits), &unlocked);
                if let Some(why) = printed_from.get(key) {
                    assert!(
                        filled["rejected"].get(*key).is_some(),
                        "{code} {key}: {why}"
                    );
                    continue;
                }
                assert_eq!(filled["rejected"], json!({}), "{code} {key}");
                let (fields, _, _) =
                    with_database(|db| print_map(db, kind, &filled["draft"])).unwrap();
                let document = bir_print::frozen_html::filled_document(slug, &fields).unwrap();
                let printed = squeezed(&printed_cells_in_order(slug, &document));
                let truncated_to_sheet = document
                    .contains("data-overflow-warning=\"text-truncated\"")
                    && document.contains(&format!(
                        "data-writer-value=\"{}\"",
                        text.to_ascii_uppercase()
                    ));
                assert!(
                    printed.contains(&squeezed(&text)) || truncated_to_sheet,
                    "{code} {key}: the whole {length} characters print or continue on additional sheet"
                );
                let cut = cut_on_the_sheet(slug, &fields, &document);
                assert!(cut.is_empty(), "{code} {key}: {cut:#?}");
                whole += 1;
            }
        }
        // Plus 2 for 1707 (PR 9): Schedules 2 and 3 row D, typed now; less
        // 2 for 1702EX Schedule 2 rows 2 and 3, shut (maintainer decision
        // (1702EX shut rows locked like 1702MX)).
        assert_eq!(whole, 159, "boxes typed long and printed whole");
    }

    /// Rules page question 4, decided 2026-10-17, end to end on every pooled
    /// address: typed on the page, saved in the draft, through the form's
    /// print map onto its sheet. Within the boxes the lines fill them; past
    /// them the whole address prints as plain type across every line; too
    /// long for that, smaller type. Nothing is lost: the printed lines put
    /// together are what the XML carries, and as much as the form keeps.
    #[test]
    fn a_long_pooled_address_prints_whole_on_every_pooled_form() {
        setup();
        let mut forms = Vec::new();
        let mut refusals = Vec::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let Some(slug) = crate::bir_module::print_slug_for(code) else {
                continue;
            };
            // 1601C's two address fields are one pool since PR 3, but its
            // sheet prints them through the print map's `derived:` keys (no
            // writer-cells join), and it refuses an address past what its
            // fields file (100 + 50), so it has no 200-character case here:
            // form_1601c_address_lines_are_one_pool checks its split and
            // field map, and the reviewed-box test above its print.
            if code == "1601C" {
                continue;
            }
            for (head, pool) in combs::pools(code) {
                forms.push(code);
                // 1701A's address pool (PR 7) prints through the print map's
                // `derived:address_line1` / `derived:address_line2` cells,
                // not a join of its field keys (rows_annual_individual.rs
                // DERIVED_POOLS); the sheet cells are those two.
                let cells = if code == "1701A" {
                    print_cells_of(
                        slug,
                        &[
                            "derived:address_line1".to_string(),
                            "derived:address_line2".to_string(),
                        ],
                    )
                } else {
                    print_cells_of(slug, &pool.keys)
                };
                let capacity: usize = pool.slots.iter().sum();
                for len in [capacity - 10, 90, 200] {
                    let typed = address_of(len);
                    let opened = open(code, page_period_of(code));
                    let filled =
                        fill_unlocked(code, &opened["draft"], json!({ &head: typed }), &[&head]);
                    assert_eq!(filled["rejected"], json!({}), "{code} {len}");
                    let draft = &filled["draft"];
                    let kept = squeezed(&xml_pool(kind, draft, &pool.keys));
                    let (fields, _, _) = with_database(|db| print_map(db, kind, draft)).unwrap();
                    let document = bir_print::frozen_html::filled_document(slug, &fields).unwrap();
                    let printed: Vec<(String, Option<f64>)> = cells
                        .iter()
                        .map(|cell| bir_print::frozen_html::printed_cell(&document, cell))
                        .collect();
                    let text: String = printed.iter().map(|(t, _)| t.as_str()).collect();
                    // The return files the address: as typed, or, where the
                    // form's own field map cuts it (1600PT/VT, 2200C/M/P and
                    // 2552 keep 160 characters, as the official form does),
                    // that much. 0619E and 0619F file nothing when BIR's own
                    // cut at character 127 lands inside an escape: the
                    // check refuses the return and says why.
                    let refused = kept.is_empty() && {
                        let errors = validated(code, draft)["errors"].to_string();
                        assert!(
                            ["0619E", "0619F"].contains(&code)
                                && errors
                                    .contains("BIR's program splits this address at character 127"),
                            "{code} {len}: the XML files no address and nothing says why: {errors}"
                        );
                        refusals.push(format!("{code} {len}"));
                        true
                    };
                    let expected = if !refused && kept.len() < squeezed(&typed).len() {
                        kept.clone()
                    } else {
                        squeezed(&typed)
                    };
                    assert_eq!(squeezed(&text), expected, "{code} {len}: nothing is lost");
                    let sizes: Vec<f64> = printed.iter().filter_map(|(_, size)| *size).collect();
                    if len < capacity {
                        assert!(sizes.is_empty(), "{code} {len}: in the boxes {printed:?}");
                        continue;
                    }
                    assert_eq!(
                        sizes.len(),
                        cells.len(),
                        "{code} {len}: plain on every line {printed:?}"
                    );
                    assert!(
                        printed.iter().all(|(t, _)| !t.trim().is_empty()),
                        "{code} {len}: every line used"
                    );
                    // At the boxes' 9 pt, plain type holds about
                    // width / (0.58 * 9) characters across the lines.
                    let room: f64 = cells
                        .iter()
                        .map(|cell| (cell_width(slug, cell) - 2.0) / (0.58 * 9.0))
                        .sum();
                    let chars = text.chars().count() + cells.len() - 1;
                    if chars as f64 > room {
                        assert!(
                            sizes.iter().all(|s| *s < 9.0),
                            "{code} {len}: shrunk {sizes:?}"
                        );
                    } else {
                        assert!(sizes.iter().all(|s| *s == 9.0), "{code} {len}: {sizes:?}");
                    }
                }
            }
        }
        refusals.sort_unstable();
        assert_eq!(
            refusals,
            ["0619E 200", "0619F 200"],
            "refused where the cut lands in an escape"
        );
        forms.sort_unstable();
        assert_eq!(
            forms,
            // Plus 1701A (PR 7): its item 9 address is one pool over both
            // combs.
            [
                "0619E", "0619F", "1600PT", "1600VT", "1701", "1701A", "1702RT", "2200C", "2200M",
                "2200P", "2552"
            ],
            "every pooled form"
        );
    }

    /// Rule 5 on 0619E and 0619F, whose draft keeps a second address line
    /// the form joins to the first: the box shows both lines as the form
    /// joins them, and an edit splits the text at the first line's 40 boxes
    /// (the space kept at the end of line 1), so both lines still fill, the
    /// joined address is what was typed, and nothing grows on later edits.
    #[test]
    fn a_second_address_line_is_not_doubled_on_edit() {
        setup();
        for (code, head) in [
            ("0619E", "frm0619E:txtAddress"),
            ("0619F", "frm0619F:txtAddress"),
        ] {
            let kind = AgentFormKind::from_code(code).unwrap();
            let opened = open(code, 1);
            let keys = combs::pools(code)[head].keys.clone();
            for (first, second) in [
                // The review's two-line example: the form joins them as they are.
                ("1 EXAMPLE STREET", "QUEZON CITY"),
                (
                    "UNIT 1203 TWELFTH FLOOR THE CURVE BLDG ",
                    "32ND STREET BONIFACIO GLOBAL CITY TAGUIG",
                ),
            ] {
                let mut draft = opened["draft"].clone();
                draft["registered_address"] = json!(first);
                draft["registered_address_2"] = json!(second);
                let checked = validated(code, &draft);
                let shown = checked["pools"][head].as_str().unwrap().to_string();
                assert_eq!(
                    shown,
                    format!("{first}{second}"),
                    "{code}: shown as the form joins it"
                );
                let xml = xml_pool(kind, &checked["draft"], &keys);
                let mut current = checked["draft"].clone();
                for _ in 0..3 {
                    let filled = fill_unlocked(code, &current, json!({ head: shown }), &[head]);
                    assert_eq!(filled["rejected"], json!({}), "{code}");
                    assert_eq!(
                        filled["pools"][head],
                        shown.as_str(),
                        "{code}: the address is not doubled"
                    );
                    assert_eq!(
                        draft_address(code, &filled["draft"]),
                        shown,
                        "{code}: the joined draft is what was typed"
                    );
                    let line1 = filled["draft"]["registered_address"].as_str().unwrap();
                    assert!(line1.trim_end().chars().count() <= 40, "{code}: {line1:?}");
                    if shown.chars().count() > 40 {
                        assert_ne!(
                            filled["draft"]["registered_address_2"], "",
                            "{code}: both lines fill"
                        );
                    }
                    current = filled["draft"].clone();
                }
                assert_eq!(
                    xml_pool(kind, &current, &keys),
                    xml,
                    "{code}: the XML carries the same address"
                );
            }
        }
    }

    /// Rule 5: fixed formats keep their printed boxes; the oracle is a few
    /// boxes read off the sheets by hand.
    #[test]
    fn fixed_formats_keep_their_printed_boxes() {
        for (code, key, slots) in [
            ("2551Q", "frm2551Qv2018:zipCode", 4),
            ("2551Q", "frm2551Qv2018:telNo", 12),
            ("2551Q", "frm2551Qv2018:registeredName", 40),
            ("1601C", "frm1601c:txtZipCode", 4),
            ("2552", "frm2552:txtPg1Pt1I7RegisteredAddress", 40),
            // PR 4: 2550M item 4, joined on the Rust side (bir-print SHEET_JOINS).
            ("2550M", "frm2550m:txtTIN1", 3),
            ("2550M", "frm2550m:txtTIN2", 3),
            ("2550M", "frm2550m:txtTIN3", 3),
            ("2550M", "frm2550m:txtBranchCode", 5),
        ] {
            let field = schema_fields(code)
                .into_iter()
                .find(|f| f["k"] == key)
                .unwrap_or_else(|| panic!("{code}: {key}"));
            assert_eq!(field["slots"], slots, "{code}: {key}");
        }
        // An email is always a plain field, whatever the schema typed it:
        // every box bound to an email field, or keyed as one.
        let mut emails = 0;
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let def = kind.definition();
            for f in schema_fields(code) {
                let key = f["k"].as_str().unwrap_or_default();
                let path = match def.bindings.get(key).map(|b| &b.binding) {
                    Some(Binding::Text { path, .. }) => path.to_ascii_lowercase(),
                    _ => String::new(),
                };
                if f["t"] == "email"
                    || path.contains("email")
                    || key.to_ascii_lowercase().contains("email")
                {
                    emails += 1;
                    assert!(f["slots"].is_null(), "{code}: {key} is an email with boxes");
                }
            }
        }
        assert!(emails > 40, "{emails} email boxes, none with slots");
        // The ones the review found drawn with boxes.
        for (code, key) in [
            ("0619E", "txtEmail"),
            ("2550Q", "frm2550qv2024:taxpayerEmailAddress"),
            ("2200T", "frm2200Tv2020:txtEmail"),
        ] {
            let field = schema_fields(code).into_iter().find(|f| f["k"] == key);
            assert!(field.is_some_and(|f| f["slots"].is_null()), "{code}: {key}");
        }
    }

    /// A value shown as nothing: blank, all zeros or unticked.
    fn shows_nothing(value: &Value) -> bool {
        let shown = value.as_str().unwrap_or_default().trim();
        shown == "false" || shown.trim_matches(['0', '.', ',', '-']).is_empty()
    }

    /// The test's own probe values for a box (not the host's list): a few
    /// numbers, words, a date and its parts, a tick, and the box's listed
    /// choices.
    fn test_probes(opened: &Value, code: &str, key: &str) -> Vec<Value> {
        let mut probes: Vec<Value> = [
            "1",
            "1000",
            "A",
            "ABC CORP",
            "01",
            "15",
            "2020",
            "01/15/2020",
            "true",
        ]
        .into_iter()
        .map(|v| json!(v))
        .collect();
        let listed = opened["options"][key]
            .as_array()
            .cloned()
            .unwrap_or_default();
        probes.extend(
            listed
                .iter()
                .filter_map(|o| o["value"].as_str())
                .map(|v| json!(v)),
        );
        probes.extend(
            schema_fields(code)
                .into_iter()
                .filter(|f| f["k"] == key)
                .flat_map(|f| f["o"].as_array().cloned().unwrap_or_default())
                .filter_map(|o| match &o {
                    Value::Object(_) => o["value"].as_str().map(|v| json!(v)),
                    Value::String(text) => Some(json!(text.split(" - ").next().unwrap_or(text))),
                    _ => None,
                }),
        );
        probes.retain(|v| !shows_nothing(v) && v != "-");
        probes
    }

    /// The boxes the host reports off.
    fn off_keys(checked: &Value) -> Vec<String> {
        // Sorted: PR 9's host gates join the batched check's own list.
        let mut keys: Vec<String> = checked["off"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        keys.sort();
        keys
    }

    /// The boxes off by the test's own probing of each conditional box
    /// alone: blank now, at least one probe taken, and every probe taken
    /// cleared by the form through the page's own fill, or refused because
    /// the answer it waits for does not hold (the host's gate refusal,
    /// rows_withholding.rs: 1602Q item 13, 1601FQ item 25; rows_income_q.rs:
    /// 1701Q's spouse part). 1600WP Schedule
    /// 1.1's filer boxes (a hand list) are off, whatever they show, while the
    /// draft's item 4 is not Yes, which is their corpus condition ("Item 4
    /// Yes."): the form's computation keeps what is typed there, so probing
    /// cannot tell, and the host's own refusal is no oracle.
    /// A probe the host refuses because the annual individual returns'
    /// spouse part is closed (PR 7) is judged by the form itself: written
    /// past the page's gate (the form's own `fill_as_user`, a TIN straight
    /// into its draft field), recomputed, its official box shows nothing.
    /// A box nothing takes but every probe is refused with exactly its
    /// reviewed tag (PR 9's host gates) is off too. 2552's gated boxes,
    /// which its corpus gives no condition, are off exactly when their
    /// hand-listed opening condition is shut (`hand_gates_2552`, backed by
    /// rules/forms/2552-v2018/fixtures/runtime-control-inventory-v796.json).
    /// 1800's and 1801's tax relief, installment frequency and its Others
    /// box (PR 10) are off, whatever they show, while the draft does not
    /// hold their corpus condition: the host refuses what is typed there,
    /// so probing cannot tell, and the host's own refusal is no oracle.
    /// The excise returns' boxes (PR 11 host gates, which their corpus gives
    /// no condition) are judged the same way on their host condition's tag,
    /// a probe the box cannot take at all (text in an amount) saying nothing;
    /// `tests::excise::pr11_every_gate_key_is_cleared_exactly_while_its_gate_is_shut`
    /// checks every key of every host gate against the form's own `compute`,
    /// shut and open.
    fn oracle_off(code: &str, checked: &Value) -> Vec<String> {
        const WP_SCHEDULE: [&str; 4] = [
            "frm1600WP:dtSched:txtTin",
            "frm1600WP:dtSched:txtFullname",
            "frm1600WP:dtSched:drpAtcCode",
            "frm1600WP:dtSched:amount",
        ];
        let corpus = conditions::tests::derived();
        let tags: Value =
            serde_json::from_str(include_str!("../../../forms/condition-labels.json")).unwrap();
        let mut keys: Vec<(String, String, String)> = corpus[code]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, condition)| {
                let tag = tags["keys"][code][key]
                    .as_str()
                    .or_else(|| tags["conditions"][code][condition.as_str().unwrap_or("")].as_str())
                    .unwrap_or("")
                    .to_string();
                (
                    key.clone(),
                    condition.as_str().unwrap_or("").to_string(),
                    tag,
                )
            })
            .collect();
        let hand = hand_gates_2552(code, &checked["draft"]);
        for (key, tag, _) in &hand {
            keys.push((key.clone(), String::new(), tag.clone()));
        }
        let excise = code.starts_with("2200");
        let mut excise_gated = BTreeSet::new();
        for key in schema_keys(code) {
            if let Some(tag) = rows_excise::host_condition(code, key) {
                excise_gated.insert(key.clone());
                keys.push((key.clone(), String::new(), tag));
            }
        }
        let draft = &checked["draft"];
        let relief = !draft["tax_relief"].is_null();
        let installment = draft["installment_granted"] == json!(true);
        let others = draft["installment_frequency"] == json!("others");
        let mut off: Vec<String> = keys
            .into_iter()
            .filter(|(key, condition, tag)| {
                let held = match (code, condition.as_str()) {
                    ("1800", "Item 13 Yes.") | ("1801", "Item 14 Yes.") => Some(relief),
                    ("1801", "Item 15D Yes.") => Some(installment),
                    ("1801", "Item 15B Yes and frequency Others.") => Some(installment && others),
                    _ => None,
                };
                if let Some(held) = held {
                    return !held;
                }
                let item_4 = code == "1600WP"
                    && condition == "Item 4 Yes."
                    && WP_SCHEDULE.iter().any(|stem| {
                        key.strip_prefix(stem)
                            .and_then(|n| n.parse::<usize>().ok())
                            .is_some_and(|n| (1..=10).contains(&n))
                    });
                if item_4 {
                    return checked["draft"]["taxes_withheld"] != json!(true);
                }
                if !shows_nothing(&checked["values"][key.as_str()]) {
                    return false;
                }
                // 2552: off exactly when its hand-listed condition is shut.
                if let Some((_, _, shut)) = hand.iter().find(|(k, _, _)| k == key) {
                    return *shut;
                }
                let (mut taken, mut refused) = (Vec::new(), Vec::new());
                for probe in test_probes(checked, code, key) {
                    let key = key.as_str();
                    let filled = fill(code, &checked["draft"], json!({ key: probe }));
                    match filled["rejected"][key].as_str() {
                        None => taken.push(shows_nothing(&filled["values"][key])),
                        Some(why)
                            if rows_withholding::is_gate_refusal(why)
                                || rows_income_q::is_gate_refusal(why) =>
                        {
                            taken.push(true);
                        }
                        Some(why) if rows_annual_individual::is_gate_refusal(code, why) => {
                            let past_gate = || -> Option<bool> {
                                let kind = kind_of(code).unwrap();
                                let mut draft = checked["draft"].clone();
                                rows_annual_individual::write_past_gate(
                                    kind, &mut draft, key, &probe,
                                )
                                .ok()?;
                                agent::compute(kind, &mut draft).ok()?;
                                // A rate box's field map always shows a
                                // rate; the draft says whether it was kept.
                                if let Some(kept) =
                                    rows_annual_individual::kept_past_gate(kind, &draft, key)
                                {
                                    return Some(shows_nothing(&json!(kept.to_string())));
                                }
                                let map = agent::field_map(kind, &draft).ok()?;
                                Some(shows_nothing(&json!(
                                    map.get(key).cloned().unwrap_or_default()
                                )))
                            };
                            if let Some(cleared) = past_gate() {
                                taken.push(cleared);
                            }
                        }
                        // On the excise returns (PR 11), a box that cannot
                        // take the probe at all (text in an amount) says
                        // nothing either way.
                        Some(why) if why != tag && (excise || excise_gated.contains(key)) => {}
                        Some(why) => refused.push(why == tag),
                    }
                }
                if taken.is_empty() {
                    !refused.is_empty() && refused.iter().all(|same| *same)
                } else {
                    taken.iter().all(|cleared| *cleared)
                }
            })
            .map(|(key, _, _)| key)
            .collect();
        off.sort();
        off
    }

    /// 2552's gated boxes, by hand (fix check 5): the official runtime keeps
    /// each disabled at load (rules/forms/2552-v2018/fixtures/
    /// runtime-control-inventory-v796.json, disabled: true; 2552's corpus
    /// records no enabled_when), with its opening condition written out and
    /// judged here on the draft: `(key, tag, shut now)`.
    fn hand_gates_2552(code: &str, draft: &Value) -> Vec<(String, String, bool)> {
        if code != "2552" {
            return Vec::new();
        }
        let offering = matches!(
            draft["transaction"].as_str(),
            Some("primary_offering" | "secondary_offering")
        );
        let used = |row: usize| {
            draft["exempt_transactions"].get(row).is_some_and(|r| {
                r["classification"]
                    .as_str()
                    .is_some_and(|c| !c.trim().is_empty())
                    || r["amount"].as_f64().is_some_and(|a| a != 0.0)
            })
        };
        let tag = "Needs item 11 = Initial Public Offering (Primary or Secondary)";
        let mut out = vec![
            (
                "frm2552:txtPg1Pt1I12NumOfShare".to_string(),
                tag.to_string(),
                !offering,
            ),
            (
                "frm2552:txtPg1Pt1I12TotShare".to_string(),
                tag.to_string(),
                !offering,
            ),
            (
                "frm2552:txtPg1P2I17TaxPaidInPrevRtrn".to_string(),
                "Needs Amended Return = Yes".to_string(),
                draft["is_amended"].as_bool() != Some(true),
            ),
        ];
        for n in 2..=5 {
            for stem in ["TransClass", "Amount"] {
                out.push((
                    format!("frm2552:txtPg2P4I{n}{stem}"),
                    format!("Needs Part IV row {}", n - 1),
                    !used(n - 2),
                ));
            }
        }
        out
    }

    /// Rule 6: a box another answer turns off is faded with what turns it
    /// on. The oracles: the corpus's own `enabled_when` (read from
    /// rules/forms) and its reviewed tag, and the form's computation, which
    /// clears every value of the test's own probe list that the page's fill
    /// takes there. On every form the host's batched check finds exactly the
    /// boxes that probing each alone finds.
    #[test]
    fn a_box_another_answer_turns_off_says_why_on_every_form() {
        setup();
        let corpus = conditions::tests::derived();
        let tags: Value =
            serde_json::from_str(include_str!("../../../forms/condition-labels.json")).unwrap();
        let mut found = BTreeMap::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let opened = open(code, page_period_of(code));
            for (key, why) in opened["off"].as_object().unwrap() {
                // 2552's PR 9 gates have no corpus condition: their tag is
                // the hand list's (hand_gates_2552).
                let host = hand_gates_2552(code, &opened["draft"])
                    .into_iter()
                    .find(|(k, _, _)| k == key)
                    .map(|(_, tag, _)| tag)
                    // The excise returns' PR 11 host gates have no corpus
                    // condition either: their tag is the host's.
                    .or_else(|| rows_excise::host_condition(code, key));
                let condition = corpus[code][key]
                    .as_str()
                    .or(host.as_deref())
                    .unwrap_or_else(|| panic!("{code}: {key}"));
                let tag = tags["keys"][code][key]
                    .as_str()
                    .or_else(|| tags["conditions"][code][condition].as_str())
                    .or(host.as_deref());
                // PR 5: 1701Q's Part II and column B, on a draft with no
                // spouse, need Civil Status = Married first (maintainer
                // decision 11's words), whatever else they need.
                let spouse_part = key.starts_with("frm1701q:txtSpouse")
                    || key.starts_with("frm1701q:optSpouse")
                    || (key.starts_with("frm1701q:txt") && key.ends_with('B'));
                let tag = if code == "1701Q" && spouse_part && opened["draft"]["has_spouse"] != true
                {
                    Some("Needs Civil Status = Married")
                } else {
                    tag
                };
                assert_eq!(why.as_str(), tag, "{code}: {key} says what turns it on");
                assert!(
                    opened["locks"][key].is_null(),
                    "{code}: {key} is off, not locked"
                );
                found.entry(code).or_insert_with(Vec::new).push(key.clone());
            }
            assert_eq!(off_keys(&opened), oracle_off(code, &opened), "{code}");
        }
        let found: BTreeMap<&str, usize> = found
            .iter()
            .map(|(code, keys)| (*code, keys.len()))
            .collect();
        assert_eq!(
            found,
            BTreeMap::from([
                // Plus 1 for 0605 (PR 9): item 17's Others (Specify) box.
                ("0605", 4),
                // B16: 0619E item 14 waits for item 4 Yes (CORPUS_GAPS_B16).
                ("0619E", 1),
                ("0619F", 2),
                // PR 3: Schedule 1.1's TIN, payee, ATC and amount, ten rows,
                // wait for item 4 Yes (the host refuses them until then).
                ("1600WP", 40),
                ("1601C", 2),
                ("1601EQ", 4),
                // PR 2 review: 1601FQ item 25 waits for Amended Return Yes.
                ("1601FQ", 1),
                // PR 2: 1602Q Item 13A and the eight Schedule 2 boxes wait for Item 13 Yes.
                ("1602Q", 12),
                ("1604C", 5),
                ("1604F", 1),
                // Plus 3 for 1606 (PR 9): item 11's list and Schedules 1
                // and 2's specifications.
                ("1606", 5),
                // Plus 18 for 1701Q (PR 5): item 17's four TIN boxes (the
                // host writes them now), item 25A's two boxes, 36B-44B and
                // 47A-52A, which the probe binds now, are off on a draft
                // with no spouse and no rate, like the rest of their part,
                // and so are items 43 and 48's "(specify)" boxes, which the
                // host closes (rows_income_q.rs).
                ("1701Q", 57),
                // 1702Q, 32 (PR 5): its schedules wait for item 5's ATC
                // (CORPUS_GAPS_PR5), 13A for item 13, 15 for the MCIT; at
                // pr0b-push 1702Q had no conditional box and no entry here.
                ("1702Q", 32),
                // PR 7: the spouse part of the annual individual returns
                // (rows_annual_individual.rs GATED), off on a fresh return
                // with no civil status: 1700 items 16-25 (17), 1701 items
                // 17-18, Part IV and Schedule 1's Spouse marks (35), 1701A
                // items 17-18 and Part V (17), 1701MS item 5 and column B of
                // Part I items 6-17 (26), plus 24 for 1701MS (PR 7 review):
                // item 18 column B, column B's amounts and item 20 of each
                // column, plus 2 for 1701MS (PR 7 review, round 2): item 16's
                // rate in each column. At pr0b-push none had an entry.
                ("1700", 17),
                // Plus 95 for 1701: the schedule input boxes of Schedules
                // 3.A, 4 and 6 in both columns wait for the graduated and
                // itemized answers (rows_annual_individual.rs GATED_BOXES):
                // Schedule 3.A items 8/9/11/19/20/21 A&B plus items 19/20's
                // descriptions (14), Schedule 4 items 1-17d A&B plus 17dDesc
                // (41), and Schedule 6's summary and NOLCO rows but the
                // computed current-year row (40).
                ("1701", 130),
                ("1701A", 17),
                // Plus 1 fewer at this head: Part V Item 6 column A is a
                // true lock while shut, not merely a faded probe-cleared box.
                ("1701MS", 51),
                // 8 for 1706 (PR 9): items 8 and 9, item 11's list,
                // Schedule 2's specification and item 18's two boxes.
                ("1706", 8),
                // Plus 1 for 1800 (PR 10): item 13A while item 13 is No.
                ("1800", 2),
                // Plus 6 for 1801 (PR 10): item 14A while item 14 is No,
                // item 15D's four frequency boxes and its Others (specify)
                // while 15D is not Yes.
                ("1801", 7),
                ("2000OT", 2),
                // PR 11's host gates on the excise returns (rows_excise.rs):
                // plus 1 for 2200A (item 15), plus 2 each for 2200AN,
                // 2200M, 2200P and 2200T (items 12A and 15), plus 72 for
                // 2200C (items 12A and 15 and Part V's 70 typed cells while
                // item 13 or 15 is not ticked), and 94 for 2200S (items 17
                // and 21 and Schedule 1's 92 boxes off a payment on actual
                // removal).
                ("2200A", 3),
                ("2200AN", 3),
                ("2200C", 73),
                ("2200M", 3),
                ("2200P", 3),
                ("2200S", 94),
                ("2200T", 3),
                // B16: 2551Q item 12's specify select waits for Item 12 Yes
                // (CORPUS_GAPS_B16).
                ("2551Q", 1),
                // 11 for 2552 (PR 9 + Item 17): items 12A and 12B, item 17
                // (while Amended Return is not Yes), and Part IV rows 2-5's
                // two boxes, which the official runtime keeps shut.
                ("2552", 11),
                // PR 4: 2553 item 13's list waits for item 13 Yes too.
                ("2553", 2),
            ])
        );
    }

    /// The return amended, the way its own editor marks it (1601C by its
    /// Item 2 Yes box).
    fn amended(code: &str, draft: &Value) -> Value {
        match AgentFormKind::from_code(code).unwrap() {
            AgentFormKind::Queueable(kind) => bir_core::with_queueable_kind!(kind, F => {
                let mut form: F = serde_json::from_value(draft.clone()).unwrap();
                assert!(form.mark_amended(), "{code} has an Amended Return item");
                serde_json::to_value(form).unwrap()
            }),
            _ => fill(code, draft, json!({"frm1601c:AmendedRtn_1": "true"}))["draft"].clone(),
        }
    }

    fn validated(code: &str, draft: &Value) -> Value {
        call_async(
            "screen_form_validate",
            vec![code.into(), json(draft.clone())],
        )
        .unwrap_or_else(|error| panic!("{code} validates: {error}"))
    }

    /// Rule 6: each box comes alive when what turns it on holds. Amended
    /// Return Yes is set the way the form's own editor sets it; the other
    /// answers are the corpus's own conditions, typed on the page.
    #[test]
    fn a_box_comes_alive_when_its_answer_holds() {
        setup();
        type Turn = fn(&str, &Value) -> Value;
        type TurnOn = Box<dyn Fn(&str, &Value) -> Value>;
        let by = |edits: Value| {
            move |code: &str, draft: &Value| fill(code, draft, edits.clone())["draft"].clone()
        };
        let cases: Vec<(&str, Vec<&str>, TurnOn)> = vec![
            (
                "1601C",
                vec!["frm1601c:txtTax28"],
                Box::new(amended as Turn),
            ),
            (
                "1601EQ",
                vec!["frm1601EQ:txtTax22"],
                Box::new(amended as Turn),
            ),
            (
                "1601FQ",
                vec!["frm1601FQ:txtTax25"],
                Box::new(amended as Turn),
            ),
            (
                "1800",
                vec!["frm1800v2018:TaxCredit17C"],
                Box::new(amended as Turn),
            ),
            (
                "1801",
                vec!["frm1801v2018:txtCredits_TaxPrev"],
                Box::new(amended as Turn),
            ),
            (
                "2000OT",
                vec!["frm2000OT:txtTax18"],
                Box::new(amended as Turn),
            ),
            (
                "2200A",
                vec!["frm2200Av2020:txtPrevReturn"],
                Box::new(amended as Turn),
            ),
            (
                "2200AN",
                vec!["frm2200ANv2018:txt19"],
                Box::new(amended as Turn),
            ),
            (
                "2200C",
                vec!["frm2200C:txtPg1P3I19PmntOnRtrnPrevFiled"],
                Box::new(amended as Turn),
            ),
            (
                "2200M",
                vec!["frm2200M:txtPg1P3I19PmntOnRtrnPrevFiled"],
                Box::new(amended as Turn),
            ),
            (
                "2200P",
                vec!["frm2200P:txtPg1P3I19PmntOnRtrnPrevFiled"],
                Box::new(amended as Turn),
            ),
            (
                "2200T",
                vec!["frm2200Tv2020:txtPrevReturn"],
                Box::new(amended as Turn),
            ),
            ("2553", vec!["frm2553:txt20A"], Box::new(amended as Turn)),
            (
                "1601C",
                vec!["frm1601c:selTreaty"],
                Box::new(by(json!({"frm1601c:SpecialTax_1": "true"}))),
            ),
            (
                "0605",
                vec!["frm0605:txtNumOfInstallment"],
                Box::new(by(json!({"frm0605:itemModeOfPayment:_1": "true"}))),
            ),
            (
                "0605",
                vec!["frm0605:itemApprovedYN:_1", "frm0605:itemApprovedYN:_2"],
                Box::new(by(json!({"frm0605:itemMannerOfPaymentB:_1": "true"}))),
            ),
            (
                "0619F",
                vec!["frm0619F:txtTax13"],
                Box::new(by(
                    json!({"frm0619F:optWithheld:Y": "true", "frm0619F:txtTaxTypeCode": "WB"}),
                )),
            ),
            (
                "0619F",
                vec!["frm0619F:txtTax14"],
                Box::new(by(
                    json!({"frm0619F:optWithheld:Y": "true", "frm0619F:txtTaxTypeCode": "WF"}),
                )),
            ),
            (
                "1601EQ",
                vec![
                    "frm1601EQ:ifRefund",
                    "frm1601EQ:ifIssueCert",
                    "frm1601EQ:ifCarriedOver",
                ],
                Box::new(by(json!({"frm1601EQ:txtTax20": "1000"}))),
            ),
            (
                "1602Q",
                vec![
                    "frm1602Q:OverRemittance1",
                    "frm1602Q:OverRemittance2",
                    "frm1602Q:OverRemittance3",
                ],
                Box::new(by(json!({"frm1602Q:txt18": "1000"}))),
            ),
            (
                "1602Q",
                vec![
                    "frm1602Q:lstSpecialTax",
                    "frm1602Q:txtSched2TreatyCode1",
                    "frm1602Q:txtSched2ATC1",
                    "frm1602Q:txtSched2TaxRate1",
                    "frm1602Q:txtSched2Interest1",
                    "frm1602Q:txtSched2TreatyCode2",
                    "frm1602Q:txtSched2ATC2",
                    "frm1602Q:txtSched2TaxRate2",
                    "frm1602Q:txtSched2Interest2",
                ],
                Box::new(by(
                    json!({"frm1602Q:OptSpecialTax1": "true", "frm1602Q:OptSpecialTax2": "false"}),
                )),
            ),
            (
                "1604C",
                vec![
                    "frm1604c:txtRefMonth",
                    "frm1604c:txtRefDate",
                    "frm1604c:txtRefYear",
                    "frm1604c:txt12",
                    "frm1604c:select13",
                ],
                Box::new(by(json!({"frm1604c:releasedOfFunds_1": "true"}))),
            ),
            (
                "1604F",
                vec!["frm1604f:availedTaxRelief"],
                Box::new(by(json!({"frm1604f:taxRelief_1": "true"}))),
            ),
            (
                "1606",
                vec!["frm1606:opt37:_1", "frm1606:opt37:_2"],
                Box::new(|code: &str, draft: &Value| {
                    fill(
                        code,
                        &amended(code, draft),
                        json!({"frm1606:txtLess": "1000"}),
                    )["draft"]
                        .clone()
                }),
            ),
            (
                "2000OT",
                vec!["frm2000OT:txtRealLocation"],
                Box::new(by(json!({"frm2000OT:rbTransNature_2": "true"}))),
            ),
            (
                "2200A",
                vec!["frm2200Av2020:treatyY"],
                Box::new(by(json!({"frm2200Av2020:optTreaty_1": "true"}))),
            ),
            // PR 3: Schedule 1.1 opens with item 4 Yes.
            (
                "1600WP",
                vec![
                    "frm1600WP:dtSched:txtTin1",
                    "frm1600WP:dtSched:txtFullname1",
                    "frm1600WP:dtSched:drpAtcCode1",
                    "frm1600WP:dtSched:amount1",
                    "frm1600WP:dtSched:txtTin10",
                    "frm1600WP:dtSched:amount10",
                ],
                Box::new(by(json!({"frm1600WP:AnyTaxHeld_1": "true"}))),
            ),
            // PR 5: 1701Q's spouse part comes alive with Civil Status =
            // Married (decision 11), its TIN boxes too.
            (
                "1701Q",
                vec![
                    "frm1701q:txtSpouseTIN1",
                    "frm1701q:txtSpouseName",
                    "frm1701q:txtSpouseRDOCode",
                    "frm1701q:optSpouseType_1",
                    "frm1701q:txt55B",
                ],
                Box::new(by(
                    json!({"page:1701Q:civilStatus": "Married", "frm1701q:optType_1": "true"}),
                )),
            ),
            // PR 5: 1702Q's schedules come alive with an ATC at item 5.
            (
                "1702Q",
                vec![
                    "frm1702q:Sched2:txtTax1",
                    "frm1702q:Sched1:txtTax1A",
                    "frm1702q:Sched4:txtOthrTxCrdts0",
                    "frm1702q:Sched4:txtTax5",
                ],
                Box::new(by(
                    json!({"frm1702q:cbATC_2": "IC010_25%", "frm1702q:rbATC_2": "true"}),
                )),
            ),
            // PR 7: the annual individual returns' spouse part comes alive
            // with its civil status, step by step (rows_annual_individual.rs
            // GATED).
            (
                "1700",
                vec!["frm1700:rdoPg1I16SpouseHasIncomeY"],
                Box::new(by(json!({"frm1700:rdoPg1I15CivilStatusM": "true"}))),
            ),
            (
                "1700",
                vec!["frm1700:rdoPg1I17FilingStatusJ"],
                Box::new(by(json!({
                    "frm1700:rdoPg1I15CivilStatusM": "true",
                    "frm1700:rdoPg1I16SpouseHasIncomeY": "true",
                }))),
            ),
            (
                "1700",
                vec![
                    "frm1700:txtPg1I21SpouseName",
                    "frm1700:txtPg1I23SpouseCitizenship",
                    "frm1700:txtSpouseRDOCode",
                    "frm1700:rdoPg1I20SpouseTaxpayerTypeE",
                    "frm1700:txtPg1I18STIN1",
                ],
                Box::new(by(json!({
                    "frm1700:rdoPg1I15CivilStatusM": "true",
                    "frm1700:rdoPg1I16SpouseHasIncomeY": "true",
                    "frm1700:rdoPg1I17FilingStatusJ": "true",
                }))),
            ),
            (
                "1701",
                vec!["frm1701:rdoPg1I17SpouseIncomeYes"],
                Box::new(by(json!({"frm1701:rdoPg1I16CivilStatusM": "true"}))),
            ),
            (
                "1701",
                vec![
                    "frm1701:txtPg2I5SpouseName",
                    "frm1701:txtPg2I7Citizenship",
                    "frm1701:txtPg2I6TelNum",
                    "frm1701:txtPg2I2SpouseRDOCode",
                    "frm1701:rdoPg2I3SpouseTypeS",
                    "frm1701:txtPg2I1TIN1",
                ],
                Box::new(by(json!({
                    "frm1701:rdoPg1I16CivilStatusM": "true",
                    "frm1701:rdoPg1I17SpouseIncomeYes": "true",
                    "frm1701:rdoPg1I18FilingStatusJ": "true",
                }))),
            ),
            (
                "1701A",
                vec!["frm1701A:optSpouseIncome_1"],
                Box::new(by(json!({"frm1701A:optCivilStatus_2": "true"}))),
            ),
            (
                "1701A",
                vec![
                    "frm1701A:txtSpouseName",
                    "frm1701A:txtSpouseCitizenship",
                    "frm1701A:txtSpouseRDOCode",
                    "frm1701A:optSpouseTaxType_1",
                    "frm1701A:txtSpouseTIN1",
                ],
                Box::new(by(json!({
                    "frm1701A:optCivilStatus_2": "true",
                    "frm1701A:optSpouseIncome_1": "true",
                    "frm1701A:optFilingStatus_1": "true",
                }))),
            ),
            (
                "1701MS",
                vec!["frm1701MS:txtIfMarriedJointlyNo5"],
                Box::new(by(json!({"frm1701MS:civilStatus": "Married"}))),
            ),
            (
                "1701MS",
                vec![
                    "frm1701MS:txtTaxpayerNo8b",
                    "frm1701MS:txtTelNum10b",
                    "frm1701MS:txtRDOCodeb",
                    "frm1701MS:txtTaxpayerNo11a1",
                    "frm1701MS:txtPg2TIN1Spouse",
                ],
                Box::new(by(json!({
                    "frm1701MS:civilStatus": "Married",
                    "frm1701MS:txtIfMarriedJointlyNo5": "true",
                }))),
            ),
            // PR 10: 1800 item 13A, 1801 item 14A, item 15D's frequency and
            // its Others (specify).
            (
                "1800",
                vec!["frm1800v2018:TaxTreaty"],
                Box::new(by(json!({"frm1800v2018:TaxTreatyYN_Y": "true"}))),
            ),
            (
                "1801",
                vec!["frm1801v2018:treatyY"],
                Box::new(by(json!({"frm1801v2018:optTreaty_1": "true"}))),
            ),
            (
                "1801",
                vec![
                    "frm1801v2018:freq_Mon",
                    "frm1801v2018:freq_Qtr",
                    "frm1801v2018:freq_Semi",
                    "frm1801v2018:freq_Other",
                ],
                Box::new(by(json!({"frm1801v2018:instGranted_1": "true"}))),
            ),
            (
                "1801",
                vec!["frm1801v2018:freqOtherInput"],
                Box::new(by(json!({
                    "frm1801v2018:instGranted_1": "true",
                    "frm1801v2018:freq_Other": "true",
                }))),
            ),
        ];
        for (code, keys, turn_on) in cases {
            let opened = open(code, page_period_of(code));
            for key in &keys {
                assert!(
                    opened["off"].get(*key).is_some(),
                    "{code}: {key} starts off"
                );
            }
            let on = turn_on(code, &opened["draft"]);
            let checked = validated(code, &on);
            for key in &keys {
                assert!(
                    checked["off"].get(*key).is_none(),
                    "{code}: {key} comes alive: {}",
                    checked["off"]
                );
                // And keeps what is typed there.
                let kept = test_probes(&checked, code, key).into_iter().any(|probe| {
                    let filled = fill(code, &on, json!({ *key: probe }));
                    filled["rejected"][*key].is_null() && !shows_nothing(&filled["values"][*key])
                });
                assert!(kept, "{code}: {key} keeps a typed value once on");
            }
            // In this state too, the host's batched check finds exactly the
            // boxes the test's own probes find off.
            assert_eq!(
                off_keys(&checked),
                oracle_off(code, &checked),
                "{code} after turning on {keys:?}"
            );
        }
    }

    /// Rule 6: the batched off check agrees with probing each box alone,
    /// across single answers that toggle the forms' conditions (amended,
    /// item answers, spouse, taxes withheld, tax type, nature, amounts).
    #[test]
    fn the_off_check_agrees_with_each_box_alone_across_answers() {
        setup();
        let states: Vec<(&str, Value)> = vec![
            ("0605", json!({"frm0605:itemModeOfPayment:_1": "true"})),
            ("0605", json!({"frm0605:itemMannerOfPayment:_5": "true"})),
            ("0619F", json!({"frm0619F:optWithheld:Y": "true"})),
            (
                "0619F",
                json!({"frm0619F:optWithheld:Y": "true", "frm0619F:txtTaxTypeCode": "WF"}),
            ),
            ("1600WP", json!({"frm1600WP:AnyTaxHeld_1": "true"})),
            ("1601C", json!({"frm1601c:SpecialTax_1": "true"})),
            ("1601C", json!({"frm1601c:AmendedRtn_1": "true"})),
            ("1601EQ", json!({"frm1601EQ:txtTax20": "1000"})),
            ("1602Q", json!({"frm1602Q:txt18": "1000"})),
            ("1602Q", json!({"frm1602Q:OptSpecialTax1": "true"})),
            ("1602Q", json!({"frm1602Q:OptSpecialTax2": "true"})),
            ("1604C", json!({"frm1604c:releasedOfFunds_1": "true"})),
            ("1604F", json!({"frm1604f:taxRelief_1": "true"})),
            ("1701Q", json!({"frm1701q:optType_1": "true"})),
            (
                "1701Q",
                json!({"frm1701q:optType_1": "true", "frm1701q:txtSpouseName": "JUAN DELA CRUZ"}),
            ),
            // PR 5: the spouse part opened from Civil Status (decision 11),
            // through each spouse answer that turns column B on or off.
            (
                "1701Q",
                json!({"page:1701Q:civilStatus": "Married", "frm1701q:optType_1": "true"}),
            ),
            (
                "1701Q",
                json!({
                    "page:1701Q:civilStatus": "Married",
                    "frm1701q:optType_1": "true",
                    "frm1701q:optSpouseType_1": "true",
                    "frm1701q:optSpouseATC_1": "true",
                    "frm1701q:optSpouseMethod:_1": "true",
                }),
            ),
            (
                "1701Q",
                json!({
                    "page:1701Q:civilStatus": "Married",
                    "frm1701q:optType_2": "true",
                    "frm1701q:optSpouseType_2": "true",
                    "frm1701q:optSpouseATC_7": "true",
                    "frm1701q:AmendedRtn_1": "true",
                }),
            ),
            (
                "1701Q",
                json!({
                    "page:1701Q:civilStatus": "Married",
                    "frm1701q:optType_1": "true",
                    "frm1701q:optSpouseType_3": "true",
                }),
            ),
            (
                "1701Q",
                json!({"page:1701Q:civilStatus": "Married", "frm1701q:optType_3": "true"}),
            ),
            // PR 5: 1702Q's schedules open with item 5's ATC.
            (
                "1702Q",
                json!({"frm1702q:cbATC_2": "IC010_25%", "frm1702q:rbATC_2": "true"}),
            ),
            (
                "1702Q",
                json!({
                    "frm1702q:cbATC_2": "IC010_25%",
                    "frm1702q:rbATC_2": "true",
                    "frm1702q:rbATC_1": "true",
                    "frm1702q:rbTxRlf_1": "true",
                    "frm1702q:rbAmendedRtn_1": "true",
                }),
            ),
            // PR 7: the annual individual returns' spouse part through each
            // answer that opens or closes a part of it.
            ("1700", json!({"frm1700:rdoPg1I15CivilStatusM": "true"})),
            (
                "1700",
                json!({
                    "frm1700:rdoPg1I15CivilStatusM": "true",
                    "frm1700:rdoPg1I16SpouseHasIncomeY": "true",
                    "frm1700:rdoPg1I17FilingStatusS": "true",
                }),
            ),
            (
                "1700",
                json!({
                    "frm1700:rdoPg1I15CivilStatusM": "true",
                    "frm1700:rdoPg1I16SpouseHasIncomeY": "true",
                    "frm1700:rdoPg1I17FilingStatusJ": "true",
                    "frm1700:rdoPg1I24SpouseForeignTaxCreditsYes": "true",
                }),
            ),
            ("1701", json!({"frm1701:rdoPg1I16CivilStatusS": "true"})),
            (
                "1701",
                json!({
                    "frm1701:rdoPg1I16CivilStatusM": "true",
                    "frm1701:rdoPg1I17SpouseIncomeYes": "true",
                    "frm1701:rdoPg1I18FilingStatusJ": "true",
                    "frm1701:rdoPg2I4ATC_II012": "true",
                }),
            ),
            (
                "1701",
                json!({
                    "frm1701:rdoPg1I16CivilStatusM": "true",
                    "frm1701:rdoPg1I17SpouseIncomeYes": "true",
                    "frm1701:rdoPg1I18FilingStatusJ": "true",
                    "frm1701:rdoPg2I4ATC_II016": "true",
                    "frm1701:rdoPg2I8ForeignTaxCreditsYes": "true",
                }),
            ),
            (
                "1701A",
                json!({"frm1701A:optCivilStatus_2": "true", "frm1701A:optSpouseIncome_2": "true"}),
            ),
            (
                "1701A",
                json!({
                    "frm1701A:optCivilStatus_2": "true",
                    "frm1701A:optSpouseIncome_1": "true",
                    "frm1701A:optFilingStatus_1": "true",
                    "frm1701A:optSpouseFTC_1": "true",
                }),
            ),
            (
                "1701MS",
                json!({"frm1701MS:civilStatus": "Married", "frm1701MS:txtIfMarriedSeparatelyNo5": "true"}),
            ),
            (
                "1701MS",
                json!({
                    "frm1701MS:civilStatus": "Married",
                    "frm1701MS:txtIfMarriedJointlyNo5": "true",
                    "frm1701MS:txtTaxpayerNo11a1": "true",
                    "frm1701MS:txtTaxpayerNo12e1": "true",
                }),
            ),
            (
                "1701MS",
                json!({
                    "frm1701MS:civilStatus": "Married",
                    "frm1701MS:txtIfMarriedJointlyNo5": "true",
                    "frm1701MS:txtTaxpayerNo11b1": "true",
                    "frm1701MS:txtTaxpayerNo12b1": "true",
                }),
            ),
            ("2000OT", json!({"frm2000OT:rbTransNature_2": "true"})),
            ("2200A", json!({"frm2200Av2020:optTreaty_1": "true"})),
            ("2553", json!({"frm2553:txt13_1": "true"})),
            // PR 10's answers.
            ("1800", json!({"frm1800v2018:TaxTreatyYN_Y": "true"})),
            ("1801", json!({"frm1801v2018:optTreaty_1": "true"})),
            ("1801", json!({"frm1801v2018:instGranted_1": "true"})),
            (
                "1801",
                json!({"frm1801v2018:instGranted_1": "true", "frm1801v2018:freq_Semi": "true"}),
            ),
            (
                "1801",
                json!({"frm1801v2018:instGranted_1": "true", "frm1801v2018:freq_Other": "true"}),
            ),
        ];
        for (code, edits) in states {
            let opened = open(code, page_period_of(code));
            let on = fill(code, &opened["draft"], edits.clone());
            let checked = validated(code, &on["draft"]);
            assert_eq!(
                off_keys(&checked),
                oracle_off(code, &checked),
                "{code} after {edits}"
            );
        }
    }

    /// Rule 8 on every form whose binding data puts Surcharge, Interest and
    /// Compromise on the shared penalty model: computed and locked by
    /// default, one Edit (sent as `unlocked`) opens the three, the total and
    /// the amount payable recompute from what was entered, the field map
    /// (the XML) carries it, and blanks bring the computed amounts back.
    #[test]
    fn penalties_are_computed_and_one_edit_overrides_all_three_on_every_form() {
        setup();
        // Parties with all three overrides on the page, read off
        // crates/bir-core/data/agent-forms (`.../penalty_overrides/...`),
        // except 0605, whose boxes are open
        // (only_0605_penalties_are_three_open_boxes).
        let expected: BTreeMap<&str, usize> = BTreeMap::from([
            ("0619E", 1),
            ("0619F", 1),
            ("1600PT", 1),
            ("1600VT", 1),
            ("1600WP", 1),
            ("1601C", 1),
            ("1601EQ", 1),
            // PR 2: 1601FQ items 28-30 bind the penalty overrides (probe.rs FILER_TYPED).
            ("1601FQ", 1),
            ("1602Q", 1),
            ("1603Q", 1),
            ("1606", 1),
            ("1700", 2),
            // PR 7 (R8.0): 1701's items 27-29, columns A and B, joined the
            // model.
            ("1701", 2),
            ("1701A", 2),
            ("1701MS", 2),
            // PR 5: 1701Q's items 64-66, columns A and B, joined the model.
            ("1701Q", 2),
            ("1702MX", 1),
            ("1702Q", 1),
            ("1702RT", 1),
            ("1706", 1),
            ("1707", 1),
            ("1707A", 1),
            ("1800", 1),
            ("1801", 1),
            ("2000", 1),
            ("2000OT", 1),
            ("2200A", 1),
            ("2200AN", 1),
            ("2200C", 1),
            ("2200M", 1),
            ("2200P", 1),
            // Plus 2200S (PR 11): Items 23A-23C are bound to the overrides.
            ("2200S", 1),
            ("2200T", 1),
            ("2550M", 1),
            ("2551Q", 1),
            ("2552", 1),
            ("2553", 1),
        ]);
        let mut found = BTreeMap::new();
        let mut not_on_return = Vec::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let def = kind.definition();
            let opened = open(code, page_period_of(code));
            for group in opened["penalties"].as_array().unwrap() {
                *found.entry(code).or_insert(0) += 1;
                assert_eq!(
                    group["edited"], false,
                    "{code}: a new return files the computed amounts"
                );
                let keys: Vec<String> = strings(&group["keys"]).into_iter().collect();
                // The component each box overrides, from its binding.
                let component = |key: &str| match &def.bindings[key].binding {
                    Binding::Amount { path, .. } => path.rsplit('/').next().unwrap().to_string(),
                    other => panic!("{code}: {key} is {other:?}"),
                };
                let typed = |key: &str| match component(key).as_str() {
                    "surcharge" => 100.0,
                    "interest" => 200.0,
                    _ => 300.0,
                };
                for key in &keys {
                    assert!(
                        !opened["values"][key].as_str().unwrap_or("").is_empty(),
                        "{code}: {key} shows its amount"
                    );
                }
                let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
                if group["applies"] == false {
                    // A party not on this return: no Edit, and what is typed
                    // there would not file. 1701Q's spouse column (PR 5) is
                    // faded instead, with what opens it (Civil Status =
                    // Married, decision 11): rule 6, not a lock.
                    for key in &keys {
                        if code == "1701Q" {
                            assert!(opened["locks"][key].is_null(), "{code}: {key}");
                            assert_eq!(
                                opened["off"][key],
                                rows_income_q::NEEDS_MARRIED,
                                "{code}: {key}"
                            );
                            continue;
                        }
                        assert_eq!(
                            opened["locks"][key],
                            penalties::NOT_ON_RETURN,
                            "{code}: {key}"
                        );
                    }
                    let edits: Map<String, Value> =
                        keys.iter().map(|k| (k.clone(), json!("1"))).collect();
                    let filled = fill_unlocked(code, &opened["draft"], Value::Object(edits), &refs);
                    let state = filled["penalties"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|g| g["keys"] == group["keys"])
                        .unwrap();
                    assert_eq!(
                        state["edited"], false,
                        "{code}: {keys:?} is cleared by its form"
                    );
                    not_on_return.push(format!("{code} {}", keys[0]));
                    continue;
                }
                // A 1701Q column still on the filer's typed amounts
                // (penalty_model_version 0, PR 5) says so; every other
                // locked penalty is computed from the due date.
                let kept = group["kept"] == true;
                for key in &keys {
                    assert_eq!(
                        opened["locks"][key],
                        if kept {
                            rows_income_q::KEPT_AS_ENTERED
                        } else {
                            penalties::LOCK
                        },
                        "{code}: {key} is locked"
                    );
                }
                let refused = fill(code, &opened["draft"], json!({ &keys[0]: "1" }));
                assert!(
                    refused["rejected"][&keys[0]].is_string(),
                    "{code}: a computed penalty needs Edit"
                );
                // One Edit: all three, typed.
                let edits: Map<String, Value> = keys
                    .iter()
                    .map(|k| (k.clone(), json!(typed(k).to_string())))
                    .collect();
                let edited = fill_unlocked(code, &opened["draft"], Value::Object(edits), &refs);
                assert_eq!(edited["rejected"], json!({}), "{code}");
                let state = edited["penalties"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|g| g["keys"] == group["keys"])
                    .unwrap();
                assert_eq!(state["edited"], true, "{code}: {keys:?}");
                let map = agent::field_map(kind, &edited["draft"]).unwrap();
                for key in &keys {
                    assert_eq!(
                        amount(&edited["values"], key),
                        typed(key),
                        "{code}: {key} shows the entry"
                    );
                    assert_eq!(
                        agent::parse_amount(&map[key]),
                        Some(typed(key)),
                        "{code}: {key} files the entry"
                    );
                }
                // The total is the sum, and the amount payable moves with it.
                let before: f64 = keys.iter().map(|k| amount(&opened["values"], k)).sum();
                // Every other box the page shows.
                let others: Vec<&String> = edited["values"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .filter(|k| !keys.contains(k))
                    .collect();
                let total = others.iter().any(|k| {
                    agent::parse_amount(edited["values"][k.as_str()].as_str().unwrap_or(""))
                        == Some(600.0)
                });
                assert!(total, "{code}: a total shows 600.00");
                // Total Penalties and the amount payable both move by the change.
                let moved = others
                    .iter()
                    .filter(|k| {
                        let was = agent::parse_amount(opened["values"][k.as_str()].as_str().unwrap_or(""));
                        let now = agent::parse_amount(edited["values"][k.as_str()].as_str().unwrap_or(""));
                        matches!((was, now), (Some(was), Some(now)) if (now - was - (600.0 - before)).abs() < 0.005)
                    })
                    .count();
                assert!(
                    moved >= 2,
                    "{code}: the total and the amount payable recompute ({moved})"
                );
                // Edited, the group stays open; blanks give the computed amounts back.
                let again = fill(code, &edited["draft"], json!({ &keys[0]: "50" }));
                assert_eq!(
                    again["rejected"],
                    json!({}),
                    "{code}: an edited group stays open"
                );
                let blanks: Map<String, Value> =
                    keys.iter().map(|k| (k.clone(), json!(""))).collect();
                let back = fill_unlocked(code, &again["draft"], Value::Object(blanks), &refs);
                assert_eq!(back["rejected"], json!({}), "{code}");
                let state = back["penalties"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|g| g["keys"] == group["keys"])
                    .unwrap();
                assert_eq!(state["edited"], false, "{code}: blanks clear the overrides");
                for key in &keys {
                    assert_eq!(
                        back["values"][key], opened["values"][key],
                        "{code}: {key} is computed again"
                    );
                }
                // The assistant has no Edit penalties (decision P4-19, PR 17):
                // on the unedited return it is refused the computed penalty
                // with the page's own reason, and once the group holds a
                // typed amount the same write goes through.
                let Err(refused) = agent::fill(
                    kind,
                    &mut opened["draft"].clone(),
                    &keys[0],
                    &json!("1"),
                    None,
                ) else {
                    panic!("{code}: an unedited computed penalty is refused to the assistant");
                };
                assert_eq!(
                    refused,
                    format!(
                        "`{}` {}",
                        keys[0],
                        opened["locks"][&keys[0]].as_str().unwrap()
                    ),
                    "{code}"
                );
                agent::fill(
                    kind,
                    &mut edited["draft"].clone(),
                    &keys[0],
                    &json!("1"),
                    None,
                )
                .unwrap_or_else(|e| panic!("{code}: {e}"));
            }
        }
        assert_eq!(found, expected);
        // The spouse's column on these returns with no spouse, and 2200S's
        // Items 23A-23C while the return is not a prepayment (PR 11).
        not_on_return.sort();
        assert_eq!(
            not_on_return,
            [
                "1700 frm1700:txtPg1I31B",
                "1701 frm1701:txtPg1I27B",
                "1701A frm1701A:txt25B",
                "1701MS frm1701MS:txtCompromise28b",
                "1701Q frm1701q:txt64B",
                "2200S frm2200S:txtTax21A",
            ]
        );
    }

    /// Rule 8 on 0619E: one Edit opens the three, but only a box the filer
    /// types becomes an override; the others stay computed and follow the
    /// tax due. Blanking a partly edited group clears all of it, a box not
    /// opened stays refused even in a batch with an opened one, and a
    /// penalty message lands on its box.
    /// Decision of 2026-10-17: 0605 has no due date to compute a penalty
    /// from, so its Surcharge, Interest and Compromise (20A-20C) are plain
    /// open boxes, with no Edit and no lock, and 20D Total Penalties stays
    /// computed. That is 0605 alone: across every form, no other penalty
    /// group is open (each keeps its locked group and Edit).
    #[test]
    fn only_0605_penalties_are_three_open_boxes() {
        setup();
        let mut open_forms = Vec::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let groups = penalties::groups(kind);
            let opened = open(code, page_period_of(code));
            if groups.is_empty() || !opened["penalties"].as_array().unwrap().is_empty() {
                continue;
            }
            open_forms.push(code);
            assert_eq!(opened["penalties"], json!([]), "{code}: no Edit");
            let def = kind.definition();
            for group in &groups {
                let typed = |key: &str| match &def.bindings[key].binding {
                    Binding::Amount { path, .. } if path.ends_with("/surcharge") => 100.0,
                    Binding::Amount { path, .. } if path.ends_with("/interest") => 200.0,
                    _ => 300.0,
                };
                for key in &group.keys {
                    assert!(opened["locks"][key].is_null(), "{code}: {key} is open");
                    assert!(opened["lock_notes"][key].is_null(), "{code}: {key}");
                }
                // Typed with nothing opened first, and filed as typed.
                let edits: Map<String, Value> = group
                    .keys
                    .iter()
                    .map(|k| (k.clone(), json!(typed(k).to_string())))
                    .collect();
                let filled = fill(code, &opened["draft"], Value::Object(edits));
                assert_eq!(filled["rejected"], json!({}), "{code}");
                let map = agent::field_map(kind, &filled["draft"]).unwrap();
                for key in &group.keys {
                    assert_eq!(amount(&filled["values"], key), typed(key), "{code}: {key}");
                    assert_eq!(
                        agent::parse_amount(&map[key]),
                        Some(typed(key)),
                        "{code}: {key} files the entry"
                    );
                }
                // The total still adds them up.
                let total = filled["values"].as_object().unwrap().iter().any(|(k, v)| {
                    !group.keys.contains(k)
                        && agent::parse_amount(v.as_str().unwrap_or("")) == Some(600.0)
                });
                assert!(total, "{code}: a total shows 600.00");
                // A blank box clears its amount (nothing is computed: 0).
                let blanks: Map<String, Value> =
                    group.keys.iter().map(|k| (k.clone(), json!(""))).collect();
                let back = fill(code, &filled["draft"], Value::Object(blanks));
                assert_eq!(back["rejected"], json!({}), "{code}");
                for key in &group.keys {
                    assert_eq!(amount(&back["values"], key), 0.0, "{code}: {key}");
                }
            }
        }
        open_forms.sort_unstable();
        assert_eq!(open_forms, ["0605"]);
        // 0605 by name: 20A-20C open, 20D Total Penalties computed.
        let opened = open("0605", 1);
        for key in [
            "frm0605:txtTax20A",
            "frm0605:txtTax20B",
            "frm0605:txtTax20C",
        ] {
            assert!(opened["locks"][key].is_null(), "{key}");
        }
        assert_eq!(opened["lock_notes"]["frm0605:txtTax20D"], NOTE_COMPUTED);
        let filled = fill(
            "0605",
            &opened["draft"],
            json!({"frm0605:txtTax20A": "10", "frm0605:txtTax20B": "20.50", "frm0605:txtTax20C": "30"}),
        );
        assert_eq!(filled["rejected"], json!({}));
        assert_eq!(amount(&filled["values"], "frm0605:txtTax20D"), 60.5);
    }

    #[test]
    fn only_a_typed_penalty_overrides_and_the_others_keep_computing() {
        setup();
        let code = "0619E";
        let [sur, int, comp] = [
            "frm0619E:txtTax17A",
            "frm0619E:txtTax17B",
            "frm0619E:txtTax17C",
        ];
        let opened = open(code, 1);
        let due = fill(
            code,
            &opened["draft"],
            json!({"frm0619E:optWithheld:Y": "true", "frm0619E:txtTax14": "10000"}),
        );
        assert_eq!(due["rejected"], json!({}));
        let computed =
            |draft: &Value, tax: &str| fill(code, draft, json!({"frm0619E:txtTax14": tax}));
        // Typed Compromise only.
        let typed = fill_unlocked(
            code,
            &due["draft"],
            json!({ comp: "500" }),
            &[sur, int, comp],
        );
        assert_eq!(typed["rejected"], json!({}));
        assert_eq!(
            typed["penalties"][0]["edited"], true,
            "an edited group stays open"
        );
        assert!(
            typed["draft"]["penalty_overrides"]["surcharge"].is_null(),
            "surcharge stays computed"
        );
        assert!(
            typed["draft"]["penalty_overrides"]["interest"].is_null(),
            "interest stays computed"
        );
        assert_eq!(amount(&typed["values"], comp), 500.0);
        // The tax due moves: surcharge and interest follow it, compromise holds.
        let moved = computed(&typed["draft"], "20000");
        let reference = computed(&due["draft"], "20000");
        assert_eq!(
            moved["values"][sur], reference["values"][sur],
            "surcharge recomputes"
        );
        assert_eq!(
            moved["values"][int], reference["values"][int],
            "interest keeps accruing"
        );
        assert_ne!(moved["values"][sur], typed["values"][sur]);
        assert_eq!(
            amount(&moved["values"], comp),
            500.0,
            "the typed compromise holds"
        );
        // Edited, a later box needs no Edit; blanks from that partly edited
        // state clear every override, none refused.
        let two = fill(code, &typed["draft"], json!({ sur: "100" }));
        assert_eq!(two["rejected"], json!({}));
        let back = fill(code, &two["draft"], json!({ sur: "", int: "", comp: "" }));
        assert_eq!(
            back["rejected"],
            json!({}),
            "use the computed amounts from a partial state"
        );
        assert_eq!(back["penalties"][0]["edited"], false);
        assert_eq!(back["values"][comp], due["values"][comp]);
        // A box not opened is refused even beside an opened one.
        let batch = fill_unlocked(
            code,
            &due["draft"],
            json!({ sur: "100", int: "200" }),
            &[sur],
        );
        assert!(batch["rejected"][int].is_string(), "{}", batch["rejected"]);
        assert!(batch["draft"]["penalty_overrides"]["interest"].is_null());
        // A negative amount's message sits on its box.
        let negative = fill_unlocked(code, &due["draft"], json!({ sur: "-5000" }), &[sur]);
        let checked = validated(code, &negative["draft"]);
        let message = checked["errors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["field"] == "item_17a_surcharge")
            .expect("a message for the negative surcharge");
        assert_eq!(message["keys"], json!([sur]));
    }

    /// Rule 8 on 1700's spouse column of a joint return: Total Penalties is a
    /// computed box though bound to the compromise override, so it is not one
    /// of the three, and an amount typed in 33B stays.
    #[test]
    fn a_spouse_penalty_typed_on_a_joint_return_stays() {
        setup();
        let code = "1700";
        let opened = open(code, 0);
        let joint = fill(
            code,
            &opened["draft"],
            json!({
                "frm1700:rdoPg1I15CivilStatusM": "true",
                "frm1700:rdoPg1I16SpouseHasIncomeY": "true",
                "frm1700:rdoPg1I17FilingStatusJ": "true",
            }),
        );
        assert_eq!(joint["rejected"], json!({}));
        let group = joint["penalties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| strings(&g["keys"]).contains("frm1700:txtPg1I33B"))
            .expect("the spouse's penalties")
            .clone();
        let keys = strings(&group["keys"]);
        assert!(
            !keys.contains("frm1700:txtPg1I34B"),
            "Total Penalties is not one of the three: {keys:?}"
        );
        assert_eq!(keys.len(), 3, "{keys:?}");
        assert_eq!(
            group["applies"], true,
            "a joint return has the spouse's column"
        );
        let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
        let typed = fill_unlocked(
            code,
            &joint["draft"],
            json!({"frm1700:txtPg1I33B": "500"}),
            &refs,
        );
        assert_eq!(typed["rejected"], json!({}));
        assert_eq!(
            amount(&typed["values"], "frm1700:txtPg1I33B"),
            500.0,
            "the typed amount stays"
        );
        assert_eq!(
            amount(&typed["values"], "frm1700:txtPg1I34B"),
            500.0
                + amount(&typed["values"], "frm1700:txtPg1I31B")
                + amount(&typed["values"], "frm1700:txtPg1I32B")
        );
    }

    #[test]
    fn an_escaped_official_value_shows_as_typed() {
        setup();
        let opened = open("1601EQ", 1);
        let key = "frm1601EQ:txtLineBus";
        assert_eq!(opened["values"][key], "Wholesale trading");
        // The official field map keeps the runtime's escape().
        let map = agent::field_map(
            AgentFormKind::from_code("1601EQ").unwrap(),
            &opened["draft"],
        )
        .unwrap();
        assert_eq!(map[key], "Wholesale%20trading");
    }

    /// open -> fill user boxes by key -> save -> reopen: the values stay.
    fn round_trip(code: &str, period: i64, edits: Value) -> Value {
        let opened = open(code, period);
        for key in edits.as_object().unwrap().keys() {
            assert!(
                schema_keys(code).contains(key),
                "{code}: {key} is on screen"
            );
            assert!(
                opened["locks"].get(key).is_none(),
                "{code}: {key} is editable"
            );
        }
        let filled = fill(code, &opened["draft"], edits.clone());
        assert_eq!(filled["rejected"], json!({}), "{code}");
        let saved = save(code, &filled["draft"]);
        assert!(saved["id"].as_i64().is_some_and(|id| id > 0), "{code}");
        let reopened = open(code, period);
        // Saving the reopened draft again updates the same row.
        save(code, &reopened["draft"]);
        let rows = call("list_drafts", vec![TIN.into(), YEAR.into()]).expect("list_drafts");
        let rows: Vec<&Value> = rows
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["form_code"] == code)
            .collect();
        assert_eq!(rows.len(), 1, "{code}: {rows:?}");
        assert_eq!(rows[0]["id"], saved["id"], "{code}");
        for (key, value) in edits.as_object().unwrap() {
            let wanted = value.as_str().unwrap();
            let got = reopened["values"][key].as_str().unwrap_or_default();
            match agent::parse_amount(wanted) {
                Some(number) if wanted != "true" => {
                    assert_eq!(agent::parse_amount(got), Some(number), "{code}: {key}")
                }
                _ => assert_eq!(got, wanted, "{code}: {key}"),
            }
            assert_eq!(
                reopened["values"][key], filled["values"][key],
                "{code}: {key}"
            );
        }
        assert_error_keys_on_screen(code, &reopened["errors"]);
        let validated = call_async(
            "screen_form_validate",
            vec![code.into(), json(reopened["draft"].clone())],
        )
        .expect("validates");
        assert_error_keys_on_screen(code, &validated["errors"]);
        reopened
    }

    #[test]
    fn form_0619e_round_trips() {
        setup();
        round_trip(
            "0619E",
            5,
            json!({
                "frm0619E:optWithheld:Y": "true",
                "frm0619E:optAmend:N": "true",
                "frm0619E:txtTax14": "2500.50",
            }),
        );
    }

    #[test]
    fn form_1601c_round_trips() {
        setup();
        round_trip(
            "1601C",
            4,
            json!({
                "frm1601c:TaxWithheld_1": "true",
                "frm1601c:CatAgent_P": "true",
                "frm1601c:txtTax14": "120000",
                "frm1601c:txtTax25": "8000",
            }),
        );
    }

    #[test]
    fn form_1601eq_round_trips() {
        setup();
        round_trip(
            "1601EQ",
            2,
            json!({
                "frm1601EQ:optWithheld:Y": "true",
                "frm1601EQ:optCategory:P": "true",
                "frm1601EQ:txtTax20": "1500",
            }),
        );
    }

    #[test]
    fn form_2550q_round_trips() {
        setup();
        round_trip(
            "2550Q",
            1,
            json!({
                "frm2550qv2024:calendarNo1": "true",
                "frm2550qv2024:exemptSales": "10000",
                "frm2550qv2024:domesticPurchase": "4000",
            }),
        );
    }

    #[test]
    fn form_2551q_round_trips() {
        setup();
        let schema = schema_keys("2551Q");
        let def = AgentFormKind::Form2551Q.definition();
        // The first unlocked amount box on screen.
        let key = def
            .fillable()
            .find(|entry| {
                schema.contains(&entry.key)
                    && matches!(
                        def.bindings.get(&entry.key).map(|bound| &bound.binding),
                        Some(agent::Binding::Amount { .. })
                    )
            })
            .expect("2551Q has an amount box")
            .key
            .clone();
        round_trip("2551Q", 2, json!({ key: "750" }));
    }

    #[test]
    fn form_2551q_email_shows_on_both_occurrences() {
        setup();
        let opened = open("2551Q", 2);
        let values = &opened["values"];
        // The field map writes the email once, under its official key; the
        // page binds the two places the official form shows it.
        assert_eq!(values["txtEmail"], "books@example.com");
        assert_eq!(values["txtEmail#occurrence-1"], "books@example.com");
        assert_eq!(values["txtEmail#occurrence-2"], "books@example.com");
        assert!(schema_keys("2551Q").contains("txtEmail#occurrence-1"));
        // The print sheet prints the same value.
        let draft: bir_core::forms::form_2551q::Form2551QDraft =
            serde_json::from_value(opened["draft"].clone()).expect("typed 2551Q");
        assert_eq!(
            draft
                .to_print_field_map()
                .get("txtEmail")
                .map(String::as_str),
            Some("books@example.com")
        );
        // Item 11 is the profile's email: a profile box (folded, with Edit),
        // and an edit opened with Edit writes the draft's email, which the
        // field map writes once, under txtEmail, for both occurrences.
        assert_eq!(
            opened["locks"]["txtEmail#occurrence-1"],
            agent::Lock::Profile.reason()
        );
        assert!(strings(&opened["profile_edit"]).contains("txtEmail#occurrence-1"));
        let refused = fill(
            "2551Q",
            &opened["draft"],
            json!({"txtEmail#occurrence-1": "other@example.com"}),
        );
        assert!(refused["rejected"]["txtEmail#occurrence-1"].is_string());
        let filled = fill_unlocked(
            "2551Q",
            &opened["draft"],
            json!({"txtEmail#occurrence-1": "other@example.com"}),
            &["txtEmail#occurrence-1"],
        );
        assert_eq!(filled["rejected"], json!({}));
        assert_eq!(filled["draft"]["email"], "other@example.com");
        for key in ["txtEmail", "txtEmail#occurrence-1", "txtEmail#occurrence-2"] {
            assert_eq!(filled["values"][key], "other@example.com", "{key}");
        }
    }

    /// The 2551Q Item 11 email the page now writes reaches the saved XML
    /// under the official key, in the official save format: the oracle is
    /// the official program's own save of the sample return
    /// (bir-core tests/sample-payloads/2551Q-122025Q1.official.xml).
    #[test]
    fn form_2551q_email_typed_on_the_page_is_in_the_official_xml() {
        setup();
        let official = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../bir-core/tests/sample-payloads/2551Q-122025Q1.official.xml"
        ))
        .expect("official 2551Q sample");
        // The official program writes `<div>txtEmail={value}txtEmail=</div>`.
        assert!(official.contains("<div>txtEmail=sample.taxpayer@example.comtxtEmail=</div>"));
        let opened = open("2551Q", 3);
        let filled = fill_unlocked(
            "2551Q",
            &opened["draft"],
            json!({"txtEmail#occurrence-1": "Filer.Q3@Example.com"}),
            &["txtEmail#occurrence-1"],
        );
        assert_eq!(filled["rejected"], json!({}));
        save("2551Q", &filled["draft"]);
        let reopened = open("2551Q", 3);
        assert_eq!(reopened["draft"]["email"], "Filer.Q3@Example.com");
        let draft: bir_core::forms::form_2551q::Form2551QDraft =
            serde_json::from_value(reopened["draft"].clone()).expect("typed 2551Q");
        let layout =
            bir_core::official_xml::layout(bir_core::forms::form_2551q_xml::FORM_2551Q_FORM_ID)
                .expect("2551Q layout");
        let xml =
            bir_core::official_xml::write(layout, &draft.to_bir_field_map()).expect("2551Q XML");
        assert!(
            xml.contains("<div>txtEmail=Filer.Q3@Example.comtxtEmail=</div>"),
            "{}",
            &xml[xml.find("txtEmail").unwrap_or(0)..][..80]
        );
        assert_eq!(xml.matches("txtEmail=Filer.Q3@Example.com").count(), 1);
        // The print shows it in Item 11.
        assert_eq!(
            draft
                .to_print_field_map()
                .get("txtEmail")
                .map(String::as_str),
            Some("Filer.Q3@Example.com")
        );
    }

    #[test]
    fn a_repeated_occurrence_follows_its_bound_box() {
        setup();
        // 1707A binds Item 11's email; its second occurrence mirrors it.
        let opened = open("1707A", 1);
        let base = "frm1707Av2021:txtI11Email";
        let repeat = "frm1707Av2021:txtI11Email#occurrence-2";
        assert_eq!(opened["values"][repeat], "books@example.com");
        assert_eq!(opened["values"][repeat], opened["values"][base]);
        // The email comes from the profile: the repeat says so too.
        assert!(
            opened["locks"][base]
                .as_str()
                .is_some_and(|lock| lock.contains("profile"))
        );
        // The repeat is never typed: it names its box, where Edit is.
        assert_eq!(
            opened["locks"][repeat],
            format!("repeats `{base}` from the tax profile; use Edit on that box")
        );
        // 2200A repeats the TIN and name header on three sheets.
        let opened = open("2200A", 3);
        for official in [
            "frm2200Av2020:tinA",
            "frm2200Av2020:branchCode",
            "frm2200Av2020:registeredName",
        ] {
            let value = &opened["values"][official];
            assert!(value.as_str().is_some_and(|v| !v.is_empty()), "{official}");
            for n in [2, 3] {
                assert_eq!(
                    &opened["values"][format!("{official}#occurrence-{n}")],
                    value
                );
            }
        }
    }

    /// Every `#occurrence-N` key on screen names the official control id the
    /// rules corpus serializes it under (`serialized_key`), which is what
    /// the alias reads.
    #[test]
    fn occurrence_keys_repeat_their_serialized_key() {
        for form in schema() {
            let package = form["id"].as_str().unwrap();
            let code = form["c"].as_str().unwrap();
            let occurrences: Vec<&String> = schema_keys(code)
                .iter()
                .filter(|key| key.contains("#occurrence-"))
                .collect();
            if occurrences.is_empty() {
                continue;
            }
            let path = format!(
                "{}/../../rules/forms/{package}/fields.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let fields: Value =
                serde_json::from_str(&std::fs::read_to_string(&path).expect(&path)).unwrap();
            for key in occurrences {
                let row = fields["fields"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|row| row["field_key"] == key.as_str())
                    .unwrap_or_else(|| panic!("{package}: {key} in fields.json"));
                assert_eq!(
                    row["serialized_key"].as_str(),
                    key.split_once("#occurrence-").map(|(official, _)| official),
                    "{package}: {key}"
                );
            }
        }
    }

    /// The existing draft paths read a draft saved through screen_form_save.
    fn existing_paths_read(code: &str, period: i64, slug: &str, edits: Value, check: (&str, f64)) {
        let opened = open(code, period);
        let filled = fill(code, &opened["draft"], edits);
        assert_eq!(filled["rejected"], json!({}), "{code}");
        save(code, &filled["draft"]);

        let rows = call("list_drafts", vec![TIN.into(), YEAR.into()]).expect("list_drafts");
        let row = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["form_code"] == code)
            .unwrap_or_else(|| panic!("{code} listed: {rows}"));
        assert_eq!(row["status"], "Draft");

        let stored = call(
            "get_form_draft",
            vec![TIN.into(), code.into(), YEAR.into(), period.into()],
        )
        .expect("get_form_draft");
        assert_eq!(stored[check.0].as_f64(), Some(check.1), "{code}: {stored}");

        // form_print_html's own steps, short of launching a browser.
        let kind = AgentFormKind::from_code(code).unwrap();
        let fields = match kind {
            AgentFormKind::Form1601C => {
                serde_json::from_value::<bir_core::forms::Form1601CDraft>(stored.clone())
                    .expect("typed 1601C")
                    .to_print_field_map()
            }
            AgentFormKind::Queueable(queueable) => bir_core::with_queueable_kind!(queueable, F => {
                serde_json::from_value::<F>(stored.clone()).expect("typed draft").print_field_map()
            }),
            AgentFormKind::Form2551Q => unreachable!(),
        };
        bir_print::frozen_html::filled_document_with_receipt(slug, &fields, None)
            .expect("print sheet fills");

        // queue_form_draft loads it and runs the queue's own checks: either
        // it queues, or it refuses on validation (never on reading the row).
        match call(
            "queue_form_draft",
            vec![TIN.into(), code.into(), YEAR.into(), period.into()],
        ) {
            Ok(id) => {
                assert!(id.as_i64().is_some());
                let reopened = open(code, period);
                assert_eq!(reopened["status"], "Queued");
                assert_eq!(reopened["editable"], false);
            }
            Err(error) => {
                let message = error.message();
                assert!(
                    !message.contains("No saved") && !message.contains("not queueable"),
                    "{code}: {message}"
                );
            }
        }
    }

    #[test]
    fn existing_paths_read_a_1601c_screen_draft() {
        setup();
        existing_paths_read(
            "1601C",
            6,
            "1601c-2018",
            json!({
                "frm1601c:TaxWithheld_1": "true",
                "frm1601c:CatAgent_P": "true",
                "frm1601c:txtTax14": "100000",
                "frm1601c:txtTax25": "5000",
            }),
            ("tax_14_total_compensation", 100_000.0),
        );
    }

    #[test]
    fn existing_paths_read_a_0619e_screen_draft() {
        setup();
        existing_paths_read(
            "0619E",
            7,
            "0619e-2018",
            json!({
                "frm0619E:optWithheld:Y": "true",
                "frm0619E:optAmend:N": "true",
                "frm0619E:txtTax14": "3000",
            }),
            ("item_14_amount_of_remittance", 3000.0),
        );
    }

    // ------------------------------------------------ PR 1: 2551Q and 2550Q

    /// One item the page draws (a field that is not hidden, a table, or a
    /// note): its part, printed number, label and keys.
    struct Shown {
        part: String,
        no: String,
        label: String,
        keys: Vec<String>,
        table: bool,
        note: Option<String>,
    }

    fn shown_items(code: &str) -> Vec<Shown> {
        let form = schema_entry(code).expect("schema entry");
        let mut out = Vec::new();
        for part in form["parts"].as_array().unwrap() {
            for item in part["items"].as_array().unwrap() {
                let table = item.get("rows").is_some();
                let keys: Vec<String> = if table {
                    item["keys"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .flat_map(|row| row.as_array().unwrap().iter())
                        .filter_map(|key| key.as_str().map(str::to_string))
                        .collect()
                } else {
                    item["f"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|field| field["t"] != "hidden")
                        .filter_map(|field| field["k"].as_str().map(str::to_string))
                        .collect()
                };
                let note = item["note"].as_str().map(str::to_string);
                if keys.is_empty() && note.is_none() {
                    continue;
                }
                out.push(Shown {
                    part: part["n"].as_str().unwrap_or("").to_string(),
                    no: item["no"].as_str().unwrap_or("").to_string(),
                    label: item["l"].as_str().unwrap_or("").to_string(),
                    keys,
                    table,
                    note,
                });
            }
        }
        out
    }

    fn parts_in_order(items: &[Shown]) -> Vec<&str> {
        let mut parts: Vec<&str> = Vec::new();
        for item in items {
            if parts.last() != Some(&item.part.as_str()) {
                parts.push(&item.part);
            }
        }
        parts
    }

    fn item_index(items: &[Shown], key: &str) -> usize {
        items
            .iter()
            .position(|item| item.keys.iter().any(|k| k == key))
            .unwrap_or_else(|| panic!("{key} is on the page"))
    }

    fn field_label(code: &str, key: &str) -> String {
        schema_fields(code)
            .into_iter()
            .find(|field| field["k"] == key)
            .and_then(|field| field["l"].as_str().map(str::to_string))
            .unwrap_or_else(|| panic!("{code}: {key}"))
    }

    /// Each box the print sheet joins at a numbered caption, with that
    /// printed number (`31A VATable Sales` -> `31A`), from the sheet's
    /// writer-cells.json: an oracle written from the printed page.
    fn printed_numbers(slug: &str) -> Vec<(String, String)> {
        let path = format!(
            "{}/../../html-frozen/{slug}/writer-cells.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let cells: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut out = Vec::new();
        for list in ["joins", "money_joins", "xbox_joins", "date_joins"] {
            for cell in cells[list].as_array().into_iter().flatten() {
                let (Some(key), Some(printed)) =
                    (cell["writer_key"].as_str(), cell["printed"].as_str())
                else {
                    continue;
                };
                let token = printed.split_whitespace().next().unwrap_or("");
                if token.starts_with(|c: char| c.is_ascii_digit())
                    && token.chars().all(|c| c.is_ascii_alphanumeric())
                {
                    out.push((key.to_string(), token.to_string()));
                }
            }
        }
        out
    }

    /// Every box on the page sits under the item number its sheet prints
    /// it at (`10A` as item 10A, `31A` and `31B` in item 31).
    fn assert_printed_items(code: &str, slug: &str) -> usize {
        let items = shown_items(code);
        let mut checked = 0;
        for (key, token) in printed_numbers(slug) {
            let Some(item) = items.iter().find(|item| item.keys.contains(&key)) else {
                continue;
            };
            let digits: String = token.chars().take_while(char::is_ascii_digit).collect();
            assert!(
                item.no == token || item.no == digits,
                "{code}: {key} printed at {token} sits under item {:?} ({})",
                item.no,
                item.label
            );
            checked += 1;
        }
        checked
    }

    /// The extracted schema entry's keys (fields and table cells), before
    /// any correction.
    fn extracted_keys(code: &str) -> BTreeSet<String> {
        let forms: Vec<Value> =
            serde_json::from_str(include_str!("../../../forms/forms-schema.json")).unwrap();
        let form = forms.iter().find(|form| form["c"] == code).unwrap();
        let mut keys = BTreeSet::new();
        for part in form["parts"].as_array().unwrap() {
            for item in part["items"].as_array().unwrap() {
                for field in item["f"].as_array().into_iter().flatten() {
                    keys.extend(field["k"].as_str().map(str::to_string));
                }
                for row in item["keys"].as_array().into_iter().flatten() {
                    for key in row.as_array().into_iter().flatten() {
                        keys.extend(key.as_str().map(str::to_string));
                    }
                }
            }
        }
        keys
    }

    /// Rule 3 on 2551Q (R3.0, R3.1, R3.2, R3.3, manual-1, manual-2): every
    /// box in the part and item the sheet prints it at, nothing in an
    /// "Additional details" group, no control lost. Oracles: the printed
    /// item numbers in order, read off html-frozen/2551q-2018 by hand, and
    /// each box's printed caption in the sheet's writer-cells joins.
    #[test]
    fn form_2551q_boxes_sit_in_their_printed_parts_and_items() {
        setup();
        let code = "2551Q";
        let items = shown_items(code);
        assert_eq!(
            parts_in_order(&items),
            [
                "Page 1",
                "Part I · Background Information",
                "Part II · Total Tax Payable",
                "Part III · Details of Payment",
                "Schedule 1 · Computation of Tax (Attach additional sheet/s, if necessary)",
            ]
        );
        let numbers: Vec<&str> = items.iter().map(|item| item.no.as_str()).collect();
        let mut expected: Vec<String> = (1..=24).map(|n| n.to_string()).collect();
        expected.extend(["", ""].map(String::from));
        expected.extend((25..=28).map(|n| n.to_string()));
        expected.extend(["", "7"].map(String::from));
        assert_eq!(numbers, expected);
        assert!(items.iter().all(|item| item.label != "Additional details"));
        // The overpayment choice right under item 24.
        let at24 = item_index(&items, "frm2551Qv2018:txt24");
        for key in ["frm2551Qv2018:overPayment1", "frm2551Qv2018:overPayment2"] {
            assert_eq!(item_index(&items, key), at24 + 1, "{key}");
        }
        assert_eq!(items[at24 + 1].label, "If overpayment, mark one box only");
        // Part III, items 25 to 28.
        for (no, stems) in [
            ("25", &["Agency", "Number", "Date", "Amount"][..]),
            ("26", &["Agency", "Number", "Date", "Amount"][..]),
            ("27", &["Agency", "Number", "Date", "Amount"][..]),
            (
                "28",
                &["Particular", "Agency", "Number", "Date", "Amount"][..],
            ),
        ] {
            for stem in stems {
                let item = &items[item_index(&items, &format!("frm2551Qv2018:txt{stem}{no}"))];
                assert_eq!(
                    (item.part.as_str(), item.no.as_str()),
                    ("Part III · Details of Payment", no)
                );
            }
        }
        // Schedule 1: its six rows, open in one table.
        let table = &items[item_index(&items, "drpATC1")];
        assert!(table.table);
        assert_eq!(table.keys.len(), 24);
        for row in 1..=6 {
            for stem in ["drpATC", "txtATCAmt", "txtATCRate", "txtATCDue"] {
                assert!(table.keys.contains(&format!("{stem}{row}")), "{stem}{row}");
            }
        }
        // Printed captions, not key text.
        for (n, name) in ["1st", "2nd", "3rd", "4th"].iter().enumerate() {
            assert_eq!(
                field_label(code, &format!("frm2551Qv2018:qtr_{}", n + 1)),
                *name
            );
        }
        assert_eq!(field_label(code, "frm2551Qv2018:txt17Specify"), "Specify");
        let checked = assert_printed_items(code, "2551q-2018");
        assert_eq!(checked, 31, "printed captions checked");
        let on_screen = schema_keys(code);
        for key in extracted_keys(code) {
            assert!(on_screen.contains(&key), "{key} is still in the schema");
        }
        // A printed box the filer cannot fill says why while it is blank.
        let opened = open(code, 3);
        let mut closed: Vec<String> = ["txtTaxAgentNo", "txtDateIssue", "txtDateExpiry"]
            .map(String::from)
            .to_vec();
        for n in 25..=28 {
            for stem in ["Agency", "Number", "Date", "Amount"] {
                closed.push(format!("frm2551Qv2018:txt{stem}{n}"));
            }
        }
        closed.push("frm2551Qv2018:txtParticular28".into());
        for key in &closed {
            assert!(opened["locks"][key].is_string(), "{key} is locked");
            assert_eq!(
                opened["values"][key].as_str().unwrap_or(""),
                "",
                "{key} is blank"
            );
            assert!(
                opened["whys"][key]
                    .as_str()
                    .is_some_and(|why| !why.is_empty()),
                "{key} says why"
            );
        }
    }

    /// Rule 3 on 2550Q (R3.0-R3.5, manual-0, -2, -3, -4, -5, -6): Part I to
    /// Part V in printed order, Items 31-61 numbered in Part IV, the
    /// schedules in Part V, item 7 TIN then branch code, one email box,
    /// printed labels. Oracles as for 2551Q (html-frozen/2550q-2024).
    #[test]
    fn form_2550q_boxes_sit_in_their_printed_parts_and_items() {
        setup();
        let code = "2550Q";
        let items = shown_items(code);
        assert_eq!(
            parts_in_order(&items),
            [
                "Page 1",
                "Part I · Background Information",
                "Part II · Total Tax Payable",
                "Part III · Details of Payment",
                "Part IV · Details of VAT Computation",
                "Part V · Schedules",
            ]
        );
        let numbers: Vec<&str> = items.iter().map(|item| item.no.as_str()).collect();
        let mut expected: Vec<String> = (1..=9).map(|n| n.to_string()).collect();
        expected.extend(["10", "10A", "11", "12", "13", "14", "14A"].map(String::from));
        expected.extend((15..=19).map(|n| n.to_string()));
        expected.push(String::new());
        expected.extend((20..=42).map(|n| n.to_string()));
        expected.push(String::new());
        expected.extend((43..=47).map(|n| n.to_string()));
        expected.push(String::new());
        expected.extend((48..=56).map(|n| n.to_string()));
        expected.push(String::new());
        expected.extend((57..=61).map(|n| n.to_string()));
        expected.extend(std::iter::repeat_n(String::new(), 7));
        assert_eq!(numbers, expected);
        assert!(items.iter().all(|item| item.label != "Additional details"));
        let item = |key: &str| &items[item_index(&items, key)];
        // Item 7: the TIN, then the branch code, as printed.
        assert_eq!(
            item("frm2550qv2024:txtTIN1").keys,
            [
                "frm2550qv2024:txtTIN1",
                "frm2550qv2024:txtTIN2",
                "frm2550qv2024:txtTIN3",
                "frm2550qv2024:branchCode"
            ]
        );
        // Item 12: one email box.
        assert_eq!(
            item("frm2550qv2024:taxpayerEmailAddress").keys,
            ["frm2550qv2024:taxpayerEmailAddress"]
        );
        // Items 3, 4 and 14 read as printed.
        assert_eq!(item("frm2550qv2024:OptQuarter1").label, "Quarter");
        assert_eq!(field_label(code, "frm2550qv2024:RtnPeriodFromNo4"), "From");
        assert_eq!(field_label(code, "frm2550qv2024:RtnPeriodToNo4"), "To");
        assert_eq!(
            item("frm2550qv2024:internationalTreatyYn").label,
            "Are you availing of tax relief under Special Law or International Tax Treaty?"
        );
        assert_eq!(
            field_label(code, "frm2550qv2024:internationalTreatyYn"),
            "Yes"
        );
        assert_eq!(field_label(code, "frm2550qv2024:specialRateYn"), "No");
        assert!(
            item("frm2550qv2024:taxpayerAddress")
                .label
                .ends_with("by using BIR Form No. 1905)")
        );
        // Items 42, 47 and 56 each under its own number.
        for n in ["42", "47", "56"] {
            assert_eq!(item(&format!("frm2550qv2024:addSpecifyNo{n}")).no, n);
        }
        // Items 31 to 61 are Part IV's.
        for n in 31..=61 {
            assert!(
                items.iter().any(|item| item.no == n.to_string()
                    && item.part == "Part IV · Details of VAT Computation"),
                "item {n} in Part IV"
            );
        }
        // Schedules 1 to 4 are Part V's.
        for key in [
            "txtDatePurchase10",
            "sched1TotalBalPrev",
            "frm2550qv2024:sched2TotalAttr",
            "txtDateCovered30",
            "sched3TotalTax",
            "txtDate40",
            "sched4AmountPaid",
        ] {
            assert_eq!(item(key).part, "Part V · Schedules", "{key}");
        }
        // Part III: items 27 to 30, which the official program gives no box.
        let payment: Vec<&Shown> = items
            .iter()
            .filter(|item| item.part == "Part III · Details of Payment")
            .collect();
        assert_eq!(
            payment
                .iter()
                .map(|item| item.no.as_str())
                .collect::<Vec<_>>(),
            ["27", "28", "29", "30"]
        );
        assert!(
            payment
                .iter()
                .all(|item| item.keys.is_empty() && item.note.is_some())
        );
        // Item 25 is the form's sum: computed on the page.
        assert!(schema_computed(code, "frm2550qv2024:penalties"));
        let checked = assert_printed_items(code, "2550q-2024");
        assert_eq!(checked, 80, "printed captions checked");
        let on_screen = schema_keys(code);
        for key in extracted_keys(code) {
            assert!(on_screen.contains(&key), "{key} is still in the schema");
        }
    }

    /// Item 25 Total Penalties is a computed box: the sum of Items 22-24,
    /// never typed (it used to be bound to the surcharge). This is NOT rule
    /// 8: 2550Q's Items 22-24 are still plain typed entries (the 2550Q model
    /// computes no penalties, and its core is out of PR 1's scope), so
    /// 2550Q R8.0 stays open.
    #[test]
    fn form_2550q_item_25_sums_the_typed_items_22_to_24() {
        setup();
        let opened = open("2550Q", 3);
        let filled = fill(
            "2550Q",
            &opened["draft"],
            json!({
                "frm2550qv2024:surcharge": "100",
                "frm2550qv2024:interest": "20",
                "frm2550qv2024:compromise": "3",
            }),
        );
        assert_eq!(filled["rejected"], json!({}));
        assert_eq!(amount(&filled["values"], "frm2550qv2024:penalties"), 123.0);
        let field = schema_fields("2550Q")
            .into_iter()
            .find(|field| field["k"] == "frm2550qv2024:penalties")
            .unwrap();
        assert_eq!(
            field["c"], 1,
            "the page draws it computed, never a typed box"
        );
        // The agent data marks it computed and binds it to nothing, so no
        // writer can type a total into the surcharge.
        let def = AgentFormKind::Queueable(QueueableKind::Form2550Q).definition();
        assert!(!def.bindings.contains_key("frm2550qv2024:penalties"));
        assert!(
            def.box_def("frm2550qv2024:penalties")
                .is_some_and(|entry| entry.computed)
        );
        assert_eq!(
            opened["locks"]["frm2550qv2024:penalties"],
            "computed by BIR's own formulas"
        );
        let typed = fill(
            "2550Q",
            &filled["draft"],
            json!({"frm2550qv2024:penalties": "999"}),
        );
        assert!(typed["rejected"]["frm2550qv2024:penalties"].is_string());
        assert_eq!(typed["draft"]["part_ii"]["item_22_surcharge"], 100.0);
    }

    /// A manual 2551Q draft blanked before anything recomputed it: the
    /// migration runs before the write, so the blank computes and the old
    /// manual amount never comes back.
    #[test]
    fn form_2551q_legacy_manual_draft_blanked_item_computes() {
        setup();
        let late = open_for(TIN, "2551Q", 2024, 1);
        let sold = fill("2551Q", &late["draft"], json!({"txtATCAmt1": "500000"}));
        let computed = amount(&sold["values"], "frm2551Qv2018:txt21");
        let mut legacy = sold["draft"].clone();
        legacy["auto_compute_penalties"] = json!(false);
        legacy["surcharge"] = json!(10.0);
        legacy["interest"] = json!(31.5);
        legacy["compromise"] = json!(5.0);
        legacy["penalty_overrides"] = json!({});
        let blanked = fill("2551Q", &legacy, json!({"frm2551Qv2018:txt21": ""}));
        assert_eq!(blanked["rejected"], json!({}));
        assert_eq!(amount(&blanked["values"], "frm2551Qv2018:txt21"), computed);
        assert!(blanked["draft"]["penalty_overrides"]["interest"].is_null());
        assert_eq!(amount(&blanked["values"], "frm2551Qv2018:txt20"), 10.0);
        assert_eq!(amount(&blanked["values"], "frm2551Qv2018:txt22"), 5.0);
    }

    /// Item 13 = 8%: the official page zeroes and disables Items 20-22, so
    /// the page locks them with that reason and refuses an amount there.
    #[test]
    fn form_2551q_eight_percent_return_refuses_penalty_amounts() {
        setup();
        let late = open_for(TIN, "2551Q", 2024, 1);
        let mut draft = late["draft"].clone();
        draft["item_13_election"] = json!("eight_percent");
        let filled = fill_unlocked(
            "2551Q",
            &draft,
            json!({"frm2551Qv2018:txt20": "100"}),
            &[
                "frm2551Qv2018:txt20",
                "frm2551Qv2018:txt21",
                "frm2551Qv2018:txt22",
            ],
        );
        let reason = filled["rejected"]["frm2551Qv2018:txt20"]
            .as_str()
            .unwrap_or("");
        assert!(reason.contains(penalties::EIGHT_PERCENT), "{reason}");
        assert_eq!(filled["penalties"][0]["applies"], false);
        assert_eq!(amount(&filled["values"], "frm2551Qv2018:txt20"), 0.0);
        assert!(filled["draft"]["penalty_overrides"]["surcharge"].is_null());
    }

    /// Rule 8 on 2551Q (R8.0, manual-0): a return that is not late shows no
    /// penalty; a late one shows the computed amounts locked, one Edit opens
    /// the three, only the typed one becomes an override (the others keep
    /// computing), the totals and the upload follow, a blank computes again.
    /// A 2551Q draft saved with the old manual switch on Item 13 = 8% keeps
    /// the amount it filed: the box says so truthfully, a blank clears it
    /// (then it is nil like any 8% return), and any other amount is refused.
    #[test]
    fn form_2551q_kept_eight_percent_amount_says_so_and_a_blank_clears_it() {
        setup();
        let kind = AgentFormKind::Form2551Q;
        let [sur, int, comp] = [
            "frm2551Qv2018:txt20",
            "frm2551Qv2018:txt21",
            "frm2551Qv2018:txt22",
        ];
        let unlocked = [sur, int, comp];
        let late = open_for(TIN, "2551Q", 2024, 1);
        let mut legacy = late["draft"].clone();
        legacy["item_13_election"] = json!("eight_percent");
        legacy["auto_compute_penalties"] = json!(false);
        legacy["surcharge"] = json!(10.0);
        legacy["interest"] = json!(0.0);
        legacy["compromise"] = json!(0.0);
        legacy["penalty_overrides"] = json!({});
        let shown = fill("2551Q", &legacy, json!({}));
        assert_eq!(amount(&shown["values"], sur), 10.0);
        assert_eq!(
            agent::field_map(kind, &shown["draft"]).unwrap()[sur],
            "10.00"
        );
        let group = &penalties::groups(kind)[0];
        assert_eq!(
            penalties::lock_reason(kind, group, &shown["draft"], sur),
            penalties::KEPT_ON_EIGHT_PERCENT
        );
        assert_eq!(
            penalties::lock_reason(kind, group, &shown["draft"], int),
            penalties::EIGHT_PERCENT
        );
        assert_eq!(
            lock_note(penalties::KEPT_ON_EIGHT_PERCENT),
            penalties::KEPT_ON_EIGHT_PERCENT
        );
        assert_eq!(
            shown["penalties"][0]["applies"], true,
            "Edit opens it to clear"
        );
        // Any other amount is refused, with the reason.
        let typed = fill_unlocked("2551Q", &shown["draft"], json!({ sur: "50" }), &unlocked);
        let reason = typed["rejected"][sur].as_str().unwrap_or("");
        assert!(
            reason.contains(penalties::KEPT_ON_EIGHT_PERCENT),
            "{reason}"
        );
        assert_eq!(amount(&typed["values"], sur), 10.0);
        // A blank clears it: nil, filed as nil.
        let cleared = fill_unlocked("2551Q", &shown["draft"], json!({ sur: "" }), &unlocked);
        assert_eq!(cleared["rejected"], json!({}));
        assert_eq!(amount(&cleared["values"], sur), 0.0);
        assert_eq!(amount(&cleared["values"], "frm2551Qv2018:txt23"), 0.0);
        assert_eq!(
            agent::field_map(kind, &cleared["draft"]).unwrap()[sur],
            "0.00"
        );
        // Now it is nil like any 8% return.
        assert_eq!(cleared["penalties"][0]["applies"], false);
        assert_eq!(
            penalties::lock_reason(kind, group, &cleared["draft"], sur),
            penalties::EIGHT_PERCENT
        );
        let again = fill_unlocked("2551Q", &cleared["draft"], json!({ sur: "50" }), &unlocked);
        let reason = again["rejected"][sur].as_str().unwrap_or("");
        assert!(reason.contains(penalties::EIGHT_PERCENT), "{reason}");
    }

    /// One batch that answers Item 13 = 8% and types Item 20: the amount is
    /// judged on the batch's 8% answer and refused with the reason, never
    /// silently zeroed by the compute.
    #[test]
    fn form_2551q_eight_percent_in_the_same_batch_refuses_item_20() {
        setup();
        let late = open_for(TIN, "2551Q", 2024, 1);
        let sur = "frm2551Qv2018:txt20";
        let unlocked = [sur, "frm2551Qv2018:txt21", "frm2551Qv2018:txt22"];
        let batch = fill_unlocked(
            "2551Q",
            &late["draft"],
            json!({ sur: "50", "frm2551Qv2018:taxRate": "2" }),
            &unlocked,
        );
        assert_eq!(batch["draft"]["item_13_election"], "eight_percent");
        let reason = batch["rejected"][sur].as_str().unwrap_or("");
        assert!(reason.contains(penalties::EIGHT_PERCENT), "{reason}");
        assert!(batch["rejected"].get("frm2551Qv2018:taxRate").is_none());
        assert_eq!(amount(&batch["values"], sur), 0.0);
        assert!(batch["draft"]["penalty_overrides"]["surcharge"].is_null());
    }

    #[test]
    fn form_2551q_penalties_are_computed_and_only_a_typed_one_overrides() {
        setup();
        let code = "2551Q";
        let [sur, int, comp] = [
            "frm2551Qv2018:txt20",
            "frm2551Qv2018:txt21",
            "frm2551Qv2018:txt22",
        ];
        let (total, payable, still) = (
            "frm2551Qv2018:txt23",
            "frm2551Qv2018:txt24",
            "frm2551Qv2018:txt19",
        );
        // Next year's last quarter is not late.
        let ahead = open_for(TIN, code, sample_year(), 4);
        let sold = fill(code, &ahead["draft"], json!({"txtATCAmt1": "500000"}));
        for key in [sur, int, comp, total] {
            assert_eq!(amount(&sold["values"], key), 0.0, "{key}");
        }
        assert_eq!(
            amount(&sold["values"], payable),
            amount(&sold["values"], still)
        );
        // Q1 2024 is long past its deadline.
        let late = open_for(TIN, code, 2024, 1);
        for key in [sur, int, comp] {
            assert_eq!(late["locks"][key], penalties::LOCK, "{key}");
        }
        let sold = fill(code, &late["draft"], json!({"txtATCAmt1": "500000"}));
        assert_eq!(sold["rejected"], json!({}));
        let computed = [sur, int, comp].map(|key| amount(&sold["values"], key));
        assert!(computed.iter().all(|value| *value > 0.0), "{computed:?}");
        let refused = fill(code, &sold["draft"], json!({ int: "123.45" }));
        assert!(
            refused["rejected"][int].is_string(),
            "a computed penalty needs Edit"
        );
        let typed = fill_unlocked(
            code,
            &sold["draft"],
            json!({ int: "123.45" }),
            &[sur, int, comp],
        );
        assert_eq!(typed["rejected"], json!({}));
        let overrides = &typed["draft"]["penalty_overrides"];
        assert!(overrides["surcharge"].is_null());
        assert_eq!(overrides["interest"], 123.45);
        assert!(overrides["compromise"].is_null());
        assert_eq!(amount(&typed["values"], sur), computed[0]);
        assert_eq!(amount(&typed["values"], int), 123.45);
        assert_eq!(amount(&typed["values"], comp), computed[2]);
        let cents = |value: f64| (value * 100.0).round() / 100.0;
        let penalties_total = cents(computed[0] + 123.45 + computed[2]);
        assert_eq!(amount(&typed["values"], total), penalties_total);
        assert_eq!(
            amount(&typed["values"], payable),
            cents(amount(&typed["values"], still) + penalties_total)
        );
        let group = &typed["penalties"][0];
        assert_eq!(group["edited"], true);
        let map = agent::field_map(AgentFormKind::Form2551Q, &typed["draft"]).unwrap();
        assert_eq!(
            map[int], "123.45",
            "the upload carries the entered interest"
        );
        let back = fill(code, &typed["draft"], json!({ int: "" }));
        assert_eq!(back["rejected"], json!({}));
        assert!(back["draft"]["penalty_overrides"]["interest"].is_null());
        assert_eq!(amount(&back["values"], int), computed[1]);
        assert_eq!(back["penalties"][0]["edited"], false);
    }

    /// The print shows page 1's TIN from the draft on both forms (preview
    /// findings 2551Q manual-3, 2550Q manual-1), and 2550Q's Item 12 the
    /// one email the page shows (manual-6). Oracle: the profile's TIN
    /// 123-456-788-00000 and email, typed here by hand.
    #[test]
    fn page_one_tin_prints_from_the_draft_on_2551q_and_2550q() {
        use bir_print::frozen_html::{filled_document, printed_text};
        setup();
        let opened = open("2551Q", 3);
        let draft: bir_core::forms::form_2551q::Form2551QDraft =
            serde_json::from_value(opened["draft"].clone()).unwrap();
        let sheet = filled_document("2551q-2018", &draft.to_print_field_map()).unwrap();
        for (name, shown) in [
            ("frm2551Qv2018:txtTIN1", "123"),
            ("frm2551Qv2018:txtTIN2", "456"),
            ("frm2551Qv2018:txtTIN3", "788"),
            ("frm2551Qv2018:txtBranchCode", "00000"),
        ] {
            assert_eq!(printed_text(&sheet, name), shown, "2551Q {name}");
        }
        let opened = open("2550Q", 3);
        let draft: bir_core::forms::form_2550q::Form2550QDraft =
            serde_json::from_value(opened["draft"].clone()).unwrap();
        let sheet = filled_document("2550q-2024", &draft.print_field_map()).unwrap();
        for (name, shown) in [
            ("frm2550qv2024:txtTIN1", "123"),
            ("frm2550qv2024:txtTIN2", "456"),
            ("frm2550qv2024:txtTIN3", "788"),
        ] {
            assert_eq!(printed_text(&sheet, name), shown, "2550Q {name}");
        }
        // writer-cells joins taxpayerEmailAddress to cell p1c48 (item 12).
        assert_eq!(printed_text(&sheet, "p1c48"), "books@example.com");
        assert_eq!(
            opened["values"]["frm2550qv2024:taxpayerEmailAddress"],
            "books@example.com"
        );
    }

    /// Boxes the 2551Q print fills by the app without a draft field (preview
    /// finding preview.1): the page shows what the print prints.
    #[test]
    fn form_2551q_page_and_print_agree_on_the_app_written_boxes() {
        setup();
        let opened = open("2551Q", 3);
        let draft: bir_core::forms::form_2551q::Form2551QDraft =
            serde_json::from_value(opened["draft"].clone()).unwrap();
        let printed = draft.to_print_field_map();
        for key in [
            "frm2551Qv2018:qtr_1",
            "frm2551Qv2018:qtr_2",
            "frm2551Qv2018:qtr_3",
            "frm2551Qv2018:qtr_4",
            "txtTaxAgentNo",
            "txtDateIssue",
            "txtDateExpiry",
        ] {
            assert_eq!(
                opened["values"][key].as_str(),
                printed.get(key).map(String::as_str),
                "{key}"
            );
        }
        // The quarter printed is the return's own.
        assert_eq!(printed["frm2551Qv2018:qtr_3"], "true");
        for key in [
            "frm2551Qv2018:qtr_1",
            "frm2551Qv2018:qtr_2",
            "frm2551Qv2018:qtr_4",
        ] {
            assert_eq!(printed[key], "false", "{key}");
        }
    }

    /// PR 7: 1700, 1701, 1701A and 1701MS.
    mod annual_individual;
    /// PR 3: the monthly withholding forms.
    mod monthly;
}

#[cfg(test)]
#[path = "screen_form_audit.rs"]
mod audit;
