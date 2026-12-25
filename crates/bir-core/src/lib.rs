#![allow(clippy::collapsible_if)]
//! # bir-core
//!
//! Core library for the BIR eBIRForms replacement.
//!
//! This crate provides all business logic for Philippine tax return filing:
//! - BIR pseudo-XML format parsing and generation
//! - Taxpayer profile management with encrypted storage
//! - Form schema engine with validation
//! - ZLib + AES-256 encryption pipeline (BIR-compatible)
//! - SFTP submission transport
//! - Reference data (RDO, ATC codes, regions, etc.)
//! - PDF generation for form printing
//!
//! This crate is UI-agnostic and can be consumed by any frontend:
//! CLI, GPUI desktop, web (via WASM), etc.

macro_rules! impl_pii_format {
    ($ty:ty, $($field:ident),+ ; $($plain:ident),+ $(,)?) => {
        impl std::fmt::Debug for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                let mut debug = f.debug_struct(stringify!($ty));
                $(debug.field(stringify!($field), &"•••");)+
                $(debug.field(stringify!($plain), &self.$plain);)+
                debug.finish_non_exhaustive()
            }
        }
    };
    ($ty:ty, $($field:ident),+ $(,)?) => {
        impl std::fmt::Debug for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                let mut debug = f.debug_struct(stringify!($ty));
                $(debug.field(stringify!($field), &"•••");)+
                debug.finish_non_exhaustive()
            }
        }
    };
}

pub mod account_details;
pub mod account_details_sync;
pub mod account_profile_sync;
pub mod account_session;
pub mod background_cron;
pub mod bir_xml;
pub mod boot_clock;
pub mod calendar_ics;
pub mod calendar_rules;
pub mod cloud_account;
pub mod config;
pub mod confirmation_sync;
pub mod confirmations;
pub mod crypto;
pub mod db;
pub mod dev_mode;
pub mod email;
pub mod email_fetcher; // legacy — kept for backward compat, delegates to `email`
pub mod export;
pub mod filing_queue;
pub mod form;
pub mod form_rules;
pub mod forms;
pub mod google_calendar;
pub mod http_timeouts;
pub mod import;
pub mod integration;
pub mod ipc;
pub mod job_display;
pub mod test_env;
#[cfg(any(test, feature = "test-support"))]
pub mod test_fixtures;
// Its master-key half (`resolve_master_key`, `KeyMode`, add-only writes) is
// used only by the SQLCipher build; Google Calendar uses the rest in both.
pub mod email_sign_in;
pub mod env_file;
pub mod install_id;
#[cfg(target_os = "macos")]
#[cfg_attr(not(feature = "sqlcipher"), allow(dead_code))]
mod keychain;
pub mod legacy_claim;
pub mod legacy_migration;
pub mod lock_timing;
pub mod log_files;
pub mod logging;
pub mod mail;
pub mod naming;
pub mod news_fetcher;
pub mod notification;
pub mod official_holidays;
pub mod official_import;
pub mod official_xml;
pub mod owner_lock;
pub mod penalties;
pub mod pin;
pub mod pin_reset;
pub mod platform;
mod private_temp;
pub mod profile;
pub mod receipt;
pub mod receipt_auth;
pub mod reference;
pub mod relay;
pub mod restore_guard;
pub mod rooms;
pub mod safe_fs;
pub mod schema;
pub mod send_in_flight;
pub mod session_epoch;
pub mod sqlcipher_import;
pub mod tax_profile;
#[cfg(test)]
pub(crate) mod test_logs;
pub mod time_utils;
pub mod transport;
pub mod validation;
pub mod validation_summary;
pub mod welcome;

/// Local mock of the BIR SFTP endpoint. Tests and the `mock-bir` feature
/// only; the shipped app never enables it.
#[cfg(any(test, feature = "mock-bir"))]
pub mod mock_bir;
#[cfg(test)]
mod mock_bir_e2e;

/// Local mock of the Buwiz relay (docs/relay.md). Tests and the `mock-relay`
/// feature only; the shipped app never enables it.
#[cfg(any(test, feature = "mock-relay"))]
pub mod mock_relay;

/// In-memory development account server. Never enabled in shipping apps.
#[cfg(any(test, feature = "mock-account"))]
pub mod mock_account;

/// The Buwiz relay client, for hosts that read the account's TINs through [`relay::submitter`] without a
/// dependency of their own on it.
pub use bir_submit;

// Re-export core types
pub use bir_rules::{
    BehaviorProfile, CompiledRuleSet, ContextFingerprint, ContextValueSnapshot, EvaluationResult,
    FieldValueSource, FormRevisionKey, InputRevision, RuleAssessment, RuleFieldRef, RuleSeverity,
    RuleViolation, ValidationContext, ValidationPhase, ValidationReport, WorkflowAction,
    WorkflowNotification, WorkflowNotificationChannel, WorkflowStateId, WorkflowTransitionError,
    WorkflowTransitionId, WorkflowTransitionResult,
};
pub use bir_xml::{
    BirXmlParseError, generate_bir_xml, parse_bir_xml_checked, parse_bir_xml_with_codec_checked,
};
pub use email::{
    ImapAuthenticator, fetch_and_process_emails, get_oauth_email, start_oauth_flow, test_connection,
};
pub use export::{
    export_database_zip, export_existing_database_zip, export_profile_backup_as_admin,
    export_profile_data,
};
pub use filing_queue::{QueueAuthSource, QueueAuthorization, QueueCompletion, parse_1601c_period};
pub use form_rules::{
    CheckedFinalCopyPayload, CheckedFinalCopyPayloadError, ShadowEvaluationOutcome,
    TrustedEvaluation, WorkflowDispatchError,
};
pub use forms::{
    ATC_TABLE_2551Q, FilingStatus, Form2551QDraft, FormDraftSummary, FormFilingProgress,
    FormSuggestion, FormSuggestionSource, FormsSetReconcileResult, QuarterState, Schedule1Row,
    find_atc, find_form, reconcile_forms_set_for_year,
};
pub use import::{extract_database_zip, import_profile_data};
pub use integration::{
    FormDraftOutput, FormMapper, IncomeCategory, IncomeSource, Mapper2551Q, MapperError,
    PayloadValidationError, SyncError, SyncResponse, SyncResult, UniversalTaxPayload,
    applicable_forms_for_profile, deadline_applies_to_profile, form_suggestions_for_profile_year,
    import_payload_directory, import_payload_file, process_sync, process_sync_json,
    profile_deadline_overrides_for_year, recurring_obligation_decisions_for_profile_and_year,
    resolve_profile_obligations_for_year,
    resolve_profile_obligations_for_year_with_global_overrides, validate_form_applicability,
    validate_payload,
};
pub use job_display::{
    FilingJobLabel, format_confirmation_poll_job_name, format_filing_period_label,
    format_submit_job_name,
};
pub use naming::{Tin, iaf_filename, savefile_name};
pub use official_import::{OfficialSavefile, import_and_submit_savefile, parse_period_code};
pub use profile::{
    ComplianceSourceMode, CorDocumentRef, CorRegistrationFacts, EmailAuthMethod,
    ManualObligationOverride, ManualObligationOverrideAction, ProfileDeadlineOverride,
    RegisteredTaxType, ResolvedTaxProfileForYear, TaxClassification, TaxProfileResolutionIssue,
    TaxProfileResolutionIssueKind, TaxProfileVersion, TaxProfileVersionSource,
    TaxProfileVersionStatus, TaxpayerProfile, VatRegistrationTextClassification,
    classify_vat_registration_text,
};
pub use receipt::{BirReceiptConfirmation, parse_bir_receipt_email, split_bir_filename};
pub use time_utils::format_next_run;
pub use validation::{ValidationError, validate_ph_phone, validate_profile, validate_zip};
pub use validation_summary::{SummaryIssue, SummaryUnavailable, ValidationSummary};
