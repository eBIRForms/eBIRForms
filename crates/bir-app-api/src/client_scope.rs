//! The one client-scope decision every host export shares. A taxpayer
//! sign-in record scopes the host to that TIN; a read error is not "no
//! client", it is a client whose scope cannot be proven, so guarded calls refuse.

use gpui_shell::{HostArguments, HostError, HostResult, HostValue};

pub const CLIENT_WRITE_REFUSED: &str =
    "A client cannot use this part. Sign in as the owner or the help desk admin.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
    Always,
    Owner,
    CreateProfile,
    OwnTin(usize),
    OwnTwoTins(usize, usize),
    OwnDraft(usize),
    ScopedRead,
    Import,
}

/// One explicit rule for every export the typed `bir` object carries. The test
/// at the bottom walks `nsh/bir/functions.ts`: an export missing here fails.
pub(crate) const RULES: &[(&str, Rule)] = &[
    ("system_info", Rule::Always),
    ("set_global_hotkey", Rule::Owner),
    ("set_log_retention", Rule::Owner),
    ("update_status", Rule::Always),
    ("install_update", Rule::Owner),
    ("dismiss_update", Rule::Owner),
    ("check_for_updates", Rule::Always),
    ("set_auto_update_download", Rule::Owner),
    ("list_profiles", Rule::ScopedRead),
    ("forms_catalog", Rule::Always),
    ("get_setting", Rule::Owner),
    ("set_setting", Rule::Owner),
    ("profile_detail", Rule::OwnTin(0)),
    ("save_profile", Rule::OwnDraft(0)),
    ("set_profile_archived", Rule::Owner),
    ("delete_profile", Rule::Owner),
    ("set_profile_pin", Rule::OwnTin(0)),
    ("set_profile_totp", Rule::OwnTin(0)),
    ("auth_state", Rule::Always),
    ("taxpayer_auth", Rule::OwnTin(0)),
    ("set_taxpayer_pin", Rule::OwnTin(0)),
    ("set_client_pin", Rule::Owner),
    ("set_taxpayer_totp", Rule::OwnTin(0)),
    ("verify_taxpayer_pin", Rule::OwnTin(0)),
    ("verify_taxpayer_totp", Rule::OwnTin(0)),
    ("sign_in_taxpayer_pin", Rule::Always),
    ("sign_in_taxpayer_totp", Rule::Always),
    ("open_taxpayer_with_admin_pin", Rule::Always),
    ("open_taxpayer_with_admin_totp", Rule::Always),
    ("verify_admin_pin", Rule::Always),
    ("verify_admin_totp", Rule::Always),
    ("set_admin_pin", Rule::Owner),
    ("set_admin_totp", Rule::Owner),
    ("setup_solo", Rule::Owner),
    ("setup_helpdesk", Rule::Owner),
    ("change_owner", Rule::Owner),
    ("change_to_helpdesk", Rule::Owner),
    ("create_recovery_key", Rule::Owner),
    ("use_recovery_key", Rule::Always),
    ("mac_login", Rule::Always),
    ("set_taxpayer_archived", Rule::Owner),
    ("delete_taxpayer", Rule::Owner),
    ("generate_totp_secret", Rule::Always),
    ("delete_setting", Rule::Owner),
    ("list_drafts", Rule::OwnTin(0)),
    ("get_form_draft", Rule::OwnTin(0)),
    ("save_form_draft", Rule::OwnTin(0)),
    ("list_queued", Rule::ScopedRead),
    ("queue_form_draft", Rule::OwnTin(0)),
    ("cancel_queued", Rule::OwnTin(0)),
    ("resolve_unknown_send", Rule::OwnTin(0)),
    ("list_deadlines", Rule::ScopedRead),
    ("import_archive", Rule::Import),
    ("export_profile", Rule::OwnTin(0)),
    ("list_background_jobs", Rule::ScopedRead),
    ("delete_background_job", Rule::Owner),
    ("archive_background_job", Rule::Owner),
    ("purge_archived_jobs", Rule::Owner),
    ("job_log_tail", Rule::Owner),
    ("record_screen_log", Rule::Owner),
    ("agent_take", Rule::Owner),
    ("pull_device_filings", Rule::Owner),
    ("shell_set_chrome", Rule::Owner),
    ("cloud_account_status", Rule::Always),
    ("cloud_account_gate", Rule::Always),
    ("cloud_account_refresh", Rule::Owner),
    ("cloud_account_sign_out", Rule::Owner),
    ("cloud_account_session_opened", Rule::Owner),
    ("cloud_account_session_closed", Rule::Owner),
    ("cloud_account_server_ended_notice", Rule::Owner),
    ("cloud_account_server_ending_notice", Rule::Owner),
    ("cloud_account_server_ending_save_done", Rule::Owner),
    ("cloud_account_server_ending_unwatch", Rule::Owner),
    ("welcome_first_time", Rule::Owner),
    ("cloud_account_email_start", Rule::Always),
    ("cloud_account_email_verify", Rule::Always),
    ("cloud_account_email_resend", Rule::Always),
    ("cloud_account_email_cancel", Rule::Always),
    ("cloud_account_email_pending", Rule::Always),
    ("cloud_pin_reset_start", Rule::Owner),
    ("cloud_pin_reset_verify", Rule::Owner),
    ("cloud_pin_reset_cancel", Rule::Owner),
    ("client_handoff_state", Rule::Always),
    ("set_client_handoff", Rule::Owner),
    ("list_taxpayers", Rule::ScopedRead),
    ("get_taxpayer", Rule::OwnTin(0)),
    ("create_taxpayer", Rule::CreateProfile),
    ("update_taxpayer", Rule::Owner),
    ("move_taxpayer_tin", Rule::Owner),
    ("create_branch", Rule::Owner),
    ("update_branch", Rule::OwnTin(0)),
    ("profile_details_state", Rule::OwnTin(0)),
    ("profile_details_notice_seen", Rule::OwnTin(0)),
    ("profile_details_merge_apply", Rule::OwnTin(0)),
    ("move_branch_code", Rule::Owner),
    ("suggest_next_branch_code", Rule::OwnTin(0)),
    ("tax_year_bounds", Rule::Always),
    ("list_tax_years", Rule::OwnTin(0)),
    ("add_tax_year", Rule::OwnTin(0)),
    ("yearly_forms", Rule::OwnTin(0)),
    ("set_yearly_forms", Rule::OwnTin(0)),
    ("list_setups", Rule::Always),
    ("apply_setup", Rule::OwnTin(0)),
    ("save_setup", Rule::OwnTin(0)),
    ("delete_setup", Rule::Owner),
    ("copy_setup_from", Rule::OwnTwoTins(0, 1)),
    ("list_form_templates", Rule::OwnTin(0)),
    ("create_template_from_latest", Rule::OwnTin(0)),
    ("create_template_from_return", Rule::Owner),
    ("delete_form_template", Rule::OwnTin(0)),
    ("template_stops", Rule::OwnTin(0)),
    ("set_template_stop", Rule::OwnTin(0)),
    ("record_income_tax_election", Rule::OwnTin(0)),
    ("income_tax_election_readiness", Rule::OwnTin(0)),
    ("confirm_income_registration", Rule::OwnTin(0)),
    ("year_facts", Rule::OwnTin(0)),
    ("set_year_facts", Rule::OwnTin(0)),
    ("tax_types_for_year", Rule::OwnTin(0)),
    ("annual_return_conflicts", Rule::Always),
    ("list_rdos", Rule::Always),
    ("list_zip_codes", Rule::Always),
    ("inbox_state", Rule::OwnTin(0)),
    ("set_inbox_app_password", Rule::Owner),
    ("set_inbox_tracking", Rule::Owner),
    ("disconnect_inbox_oauth", Rule::Owner),
    ("connect_inbox_oauth", Rule::Owner),
    ("test_inbox_connection", Rule::OwnTin(0)),
    ("check_inbox_now", Rule::OwnTin(0)),
    ("list_send_grants", Rule::OwnTin(0)),
    ("grant_send", Rule::Owner),
    ("revoke_send", Rule::OwnTin(0)),
    ("account_tins", Rule::Owner),
    ("activate_tin", Rule::Owner),
    ("create_verify_tin", Rule::Owner),
    ("replace_verification_profile", Rule::Owner),
    ("account_invites", Rule::Owner),
    ("list_account_confirmations", Rule::Owner),
    ("fetch_account_confirmation", Rule::Owner),
    ("open_account_confirmation", Rule::Owner),
    ("mail_state", Rule::Owner),
    ("list_mail", Rule::Owner),
    ("mail_waiting", Rule::Owner),
    ("open_mail_letter", Rule::Owner),
    ("mark_mail_read", Rule::Owner),
    ("check_mail", Rule::Owner),
    ("ask_to_file", Rule::Owner),
    ("account_access_requests", Rule::Owner),
    ("answer_access_request", Rule::Owner),
    ("test_sharing", Rule::Owner),
    ("verification_profile", Rule::Owner),
    ("test_set_verification_state", Rule::Owner),
    ("delete_verification_paper", Rule::Owner),
    ("create_verification_handoff", Rule::Owner),
    ("poll_verification_handoff", Rule::Owner),
    ("test_handoff_upload", Rule::Owner),
    ("verification_qr_svg", Rule::Always),
    ("screen_form_schema", Rule::Always),
    ("screen_forms_index", Rule::Always),
    ("screen_form_open", Rule::OwnTin(0)),
    ("screen_form_sample", Rule::OwnTin(0)),
    ("screen_form_amend", Rule::OwnTin(0)),
    ("screen_form_filed_original", Rule::Owner),
    ("screen_form_sample_period", Rule::OwnTin(0)),
    ("screen_form_fill", Rule::OwnDraft(1)),
    ("screen_form_remove_row", Rule::OwnDraft(1)),
    ("screen_form_use_profile", Rule::OwnDraft(3)),
    ("screen_form_validate", Rule::OwnDraft(1)),
    ("screen_form_save", Rule::OwnDraft(1)),
    ("screen_form_print", Rule::OwnDraft(1)),
    ("screen_form_print_sample", Rule::OwnDraft(1)),
    ("screen_form_preview_sync", Rule::OwnDraft(1)),
    ("screen_form_queue_check", Rule::OwnDraft(1)),
    ("screen_form_save_to_profile", Rule::OwnDraft(3)),
    ("screen_form_profile_asked", Rule::OwnTin(0)),
    ("screen_form_queue", Rule::OwnDraft(1)),
    ("screen_form_cancel_queue", Rule::OwnDraft(1)),
    ("screen_form_notes_seen", Rule::Owner),
    ("screen_form_check_notice", Rule::OwnDraft(1)),
    ("screen_form_receipt_answer", Rule::OwnDraft(1)),
    ("screen_form_forget_inline_clearances", Rule::OwnDraft(0)),
    ("deadlines_between", Rule::ScopedRead),
    ("as_needed_forms", Rule::Owner),
    ("list_returns", Rule::ScopedRead),
    ("legacy_standard_folders", Rule::Owner),
    ("legacy_scan_folder", Rule::Owner),
    ("legacy_scan_standard", Rule::Owner),
    ("legacy_import", Rule::Import),
    ("legacy_scan_cancel", Rule::Owner),
    ("list_legacy_filed_returns", Rule::OwnTin(0)),
    ("owner_lock_state", Rule::Always),
    ("set_owner_pin", Rule::Owner),
    ("verify_owner_pin", Rule::Always),
    ("lock_now", Rule::Always),
    ("migration_state", Rule::Always),
    ("migration_try_again", Rule::Always),
    ("migration_offer_answer", Rule::Owner),
    ("legacy_first_app_retry", Rule::Owner),
    ("returns_waiting_count", Rule::Owner),
    ("safety_copy_status", Rule::Owner),
    ("import_safety_copy_status", Rule::Owner),
    ("undo_last_import", Rule::Owner),
    ("legacy_unlock_state", Rule::Owner),
    ("legacy_unlock_try", Rule::Owner),
    ("legacy_unlock_not_mine", Rule::Owner),
    ("legacy_unlock_not_now", Rule::Owner),
    ("owner_biometric_state", Rule::Always),
    ("set_owner_biometrics", Rule::Owner),
    ("unlock_owner_biometric", Rule::Always),
    ("prove_device_owner", Rule::Always),
    ("verify_owner_totp", Rule::Always),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FirstPinRule {
    Allow,
    Refuse,
}

/// Every export's answer while a first owner PIN is still owed. Anything outside the
/// allow-list is refused before its body runs; a verb added without a row is refused here
/// and fails the registration-walking test below.
const FIRST_PIN_RULES: &[(&str, FirstPinRule)] = &[
    ("system_info", FirstPinRule::Allow),
    ("set_global_hotkey", FirstPinRule::Refuse),
    ("set_log_retention", FirstPinRule::Refuse),
    ("update_status", FirstPinRule::Allow),
    ("install_update", FirstPinRule::Refuse),
    ("dismiss_update", FirstPinRule::Refuse),
    ("check_for_updates", FirstPinRule::Refuse),
    ("set_auto_update_download", FirstPinRule::Refuse),
    ("list_profiles", FirstPinRule::Refuse),
    ("forms_catalog", FirstPinRule::Allow),
    ("get_setting", FirstPinRule::Refuse),
    ("set_setting", FirstPinRule::Refuse),
    ("profile_detail", FirstPinRule::Refuse),
    ("save_profile", FirstPinRule::Refuse),
    ("set_profile_archived", FirstPinRule::Refuse),
    ("delete_profile", FirstPinRule::Refuse),
    ("set_profile_pin", FirstPinRule::Refuse),
    ("set_profile_totp", FirstPinRule::Refuse),
    ("auth_state", FirstPinRule::Allow),
    ("taxpayer_auth", FirstPinRule::Refuse),
    ("set_taxpayer_pin", FirstPinRule::Refuse),
    ("set_client_pin", FirstPinRule::Refuse),
    ("set_taxpayer_totp", FirstPinRule::Refuse),
    ("verify_taxpayer_pin", FirstPinRule::Allow),
    ("verify_taxpayer_totp", FirstPinRule::Allow),
    ("sign_in_taxpayer_pin", FirstPinRule::Allow),
    ("sign_in_taxpayer_totp", FirstPinRule::Allow),
    ("open_taxpayer_with_admin_pin", FirstPinRule::Allow),
    ("open_taxpayer_with_admin_totp", FirstPinRule::Allow),
    ("verify_admin_pin", FirstPinRule::Allow),
    ("verify_admin_totp", FirstPinRule::Allow),
    ("set_admin_pin", FirstPinRule::Refuse),
    ("set_admin_totp", FirstPinRule::Refuse),
    ("setup_solo", FirstPinRule::Refuse),
    ("setup_helpdesk", FirstPinRule::Refuse),
    ("change_owner", FirstPinRule::Refuse),
    ("change_to_helpdesk", FirstPinRule::Refuse),
    ("create_recovery_key", FirstPinRule::Refuse),
    ("use_recovery_key", FirstPinRule::Allow),
    ("mac_login", FirstPinRule::Refuse),
    ("set_taxpayer_archived", FirstPinRule::Refuse),
    ("delete_taxpayer", FirstPinRule::Refuse),
    ("generate_totp_secret", FirstPinRule::Refuse),
    ("delete_setting", FirstPinRule::Refuse),
    ("list_drafts", FirstPinRule::Refuse),
    ("get_form_draft", FirstPinRule::Refuse),
    ("save_form_draft", FirstPinRule::Refuse),
    ("list_queued", FirstPinRule::Refuse),
    ("queue_form_draft", FirstPinRule::Refuse),
    ("cancel_queued", FirstPinRule::Refuse),
    ("resolve_unknown_send", FirstPinRule::Refuse),
    ("list_deadlines", FirstPinRule::Refuse),
    ("import_archive", FirstPinRule::Refuse),
    ("export_profile", FirstPinRule::Refuse),
    ("list_background_jobs", FirstPinRule::Refuse),
    ("delete_background_job", FirstPinRule::Refuse),
    ("archive_background_job", FirstPinRule::Refuse),
    ("purge_archived_jobs", FirstPinRule::Refuse),
    ("job_log_tail", FirstPinRule::Refuse),
    ("record_screen_log", FirstPinRule::Allow),
    ("agent_take", FirstPinRule::Refuse),
    ("pull_device_filings", FirstPinRule::Refuse),
    ("shell_set_chrome", FirstPinRule::Allow),
    ("cloud_account_status", FirstPinRule::Allow),
    ("cloud_account_gate", FirstPinRule::Allow),
    ("cloud_account_refresh", FirstPinRule::Allow),
    ("cloud_account_sign_out", FirstPinRule::Allow),
    ("cloud_account_session_opened", FirstPinRule::Allow),
    ("cloud_account_session_closed", FirstPinRule::Allow),
    ("cloud_account_server_ended_notice", FirstPinRule::Allow),
    ("cloud_account_server_ending_notice", FirstPinRule::Allow),
    ("cloud_account_server_ending_save_done", FirstPinRule::Allow),
    ("cloud_account_server_ending_unwatch", FirstPinRule::Allow),
    ("welcome_first_time", FirstPinRule::Refuse),
    ("cloud_account_email_start", FirstPinRule::Allow),
    ("cloud_account_email_verify", FirstPinRule::Allow),
    ("cloud_account_email_resend", FirstPinRule::Allow),
    ("cloud_account_email_cancel", FirstPinRule::Allow),
    ("cloud_account_email_pending", FirstPinRule::Allow),
    ("cloud_pin_reset_start", FirstPinRule::Allow),
    ("cloud_pin_reset_verify", FirstPinRule::Allow),
    ("cloud_pin_reset_cancel", FirstPinRule::Allow),
    ("client_handoff_state", FirstPinRule::Allow),
    ("set_client_handoff", FirstPinRule::Refuse),
    ("list_taxpayers", FirstPinRule::Refuse),
    ("get_taxpayer", FirstPinRule::Refuse),
    ("create_taxpayer", FirstPinRule::Refuse),
    ("update_taxpayer", FirstPinRule::Refuse),
    ("move_taxpayer_tin", FirstPinRule::Refuse),
    ("create_branch", FirstPinRule::Refuse),
    ("update_branch", FirstPinRule::Refuse),
    ("profile_details_state", FirstPinRule::Refuse),
    ("profile_details_notice_seen", FirstPinRule::Refuse),
    ("profile_details_merge_apply", FirstPinRule::Refuse),
    ("move_branch_code", FirstPinRule::Refuse),
    ("suggest_next_branch_code", FirstPinRule::Refuse),
    ("tax_year_bounds", FirstPinRule::Allow),
    ("list_tax_years", FirstPinRule::Refuse),
    ("add_tax_year", FirstPinRule::Refuse),
    ("yearly_forms", FirstPinRule::Refuse),
    ("set_yearly_forms", FirstPinRule::Refuse),
    ("list_setups", FirstPinRule::Refuse),
    ("apply_setup", FirstPinRule::Refuse),
    ("save_setup", FirstPinRule::Refuse),
    ("delete_setup", FirstPinRule::Refuse),
    ("copy_setup_from", FirstPinRule::Refuse),
    ("list_form_templates", FirstPinRule::Refuse),
    ("create_template_from_latest", FirstPinRule::Refuse),
    ("create_template_from_return", FirstPinRule::Refuse),
    ("delete_form_template", FirstPinRule::Refuse),
    ("template_stops", FirstPinRule::Refuse),
    ("set_template_stop", FirstPinRule::Refuse),
    ("record_income_tax_election", FirstPinRule::Refuse),
    ("income_tax_election_readiness", FirstPinRule::Refuse),
    ("confirm_income_registration", FirstPinRule::Refuse),
    ("year_facts", FirstPinRule::Refuse),
    ("set_year_facts", FirstPinRule::Refuse),
    ("tax_types_for_year", FirstPinRule::Refuse),
    ("annual_return_conflicts", FirstPinRule::Allow),
    ("list_rdos", FirstPinRule::Allow),
    ("list_zip_codes", FirstPinRule::Allow),
    ("inbox_state", FirstPinRule::Refuse),
    ("set_inbox_app_password", FirstPinRule::Refuse),
    ("set_inbox_tracking", FirstPinRule::Refuse),
    ("disconnect_inbox_oauth", FirstPinRule::Refuse),
    ("connect_inbox_oauth", FirstPinRule::Refuse),
    ("test_inbox_connection", FirstPinRule::Refuse),
    ("check_inbox_now", FirstPinRule::Refuse),
    ("list_send_grants", FirstPinRule::Refuse),
    ("grant_send", FirstPinRule::Refuse),
    ("revoke_send", FirstPinRule::Refuse),
    ("account_tins", FirstPinRule::Refuse),
    ("activate_tin", FirstPinRule::Refuse),
    ("create_verify_tin", FirstPinRule::Refuse),
    ("replace_verification_profile", FirstPinRule::Refuse),
    ("account_invites", FirstPinRule::Refuse),
    ("list_account_confirmations", FirstPinRule::Refuse),
    ("fetch_account_confirmation", FirstPinRule::Refuse),
    ("open_account_confirmation", FirstPinRule::Refuse),
    ("mail_state", FirstPinRule::Refuse),
    ("list_mail", FirstPinRule::Refuse),
    ("mail_waiting", FirstPinRule::Refuse),
    ("open_mail_letter", FirstPinRule::Refuse),
    ("mark_mail_read", FirstPinRule::Refuse),
    ("check_mail", FirstPinRule::Refuse),
    ("ask_to_file", FirstPinRule::Refuse),
    ("account_access_requests", FirstPinRule::Refuse),
    ("answer_access_request", FirstPinRule::Refuse),
    ("test_sharing", FirstPinRule::Refuse),
    ("verification_profile", FirstPinRule::Refuse),
    ("test_set_verification_state", FirstPinRule::Refuse),
    ("delete_verification_paper", FirstPinRule::Refuse),
    ("create_verification_handoff", FirstPinRule::Refuse),
    ("poll_verification_handoff", FirstPinRule::Refuse),
    ("test_handoff_upload", FirstPinRule::Refuse),
    ("verification_qr_svg", FirstPinRule::Allow),
    ("screen_form_schema", FirstPinRule::Allow),
    ("screen_forms_index", FirstPinRule::Allow),
    ("screen_form_open", FirstPinRule::Refuse),
    ("screen_form_sample", FirstPinRule::Refuse),
    ("screen_form_amend", FirstPinRule::Refuse),
    ("screen_form_filed_original", FirstPinRule::Refuse),
    ("screen_form_sample_period", FirstPinRule::Refuse),
    ("screen_form_fill", FirstPinRule::Refuse),
    ("screen_form_remove_row", FirstPinRule::Refuse),
    ("screen_form_use_profile", FirstPinRule::Refuse),
    ("screen_form_validate", FirstPinRule::Refuse),
    ("screen_form_save", FirstPinRule::Refuse),
    ("screen_form_print", FirstPinRule::Refuse),
    ("screen_form_print_sample", FirstPinRule::Refuse),
    ("screen_form_preview_sync", FirstPinRule::Refuse),
    ("screen_form_queue_check", FirstPinRule::Refuse),
    ("screen_form_save_to_profile", FirstPinRule::Refuse),
    ("screen_form_profile_asked", FirstPinRule::Refuse),
    ("screen_form_queue", FirstPinRule::Refuse),
    ("screen_form_cancel_queue", FirstPinRule::Refuse),
    ("screen_form_notes_seen", FirstPinRule::Refuse),
    ("screen_form_check_notice", FirstPinRule::Refuse),
    ("screen_form_receipt_answer", FirstPinRule::Refuse),
    ("screen_form_forget_inline_clearances", FirstPinRule::Refuse),
    ("deadlines_between", FirstPinRule::Refuse),
    ("as_needed_forms", FirstPinRule::Refuse),
    ("list_returns", FirstPinRule::Refuse),
    ("legacy_standard_folders", FirstPinRule::Refuse),
    ("legacy_scan_folder", FirstPinRule::Refuse),
    ("legacy_scan_standard", FirstPinRule::Refuse),
    ("legacy_import", FirstPinRule::Refuse),
    ("legacy_scan_cancel", FirstPinRule::Refuse),
    ("list_legacy_filed_returns", FirstPinRule::Refuse),
    ("owner_lock_state", FirstPinRule::Allow),
    ("set_owner_pin", FirstPinRule::Allow),
    ("verify_owner_pin", FirstPinRule::Allow),
    ("lock_now", FirstPinRule::Allow),
    ("migration_state", FirstPinRule::Allow),
    ("migration_try_again", FirstPinRule::Allow),
    ("migration_offer_answer", FirstPinRule::Allow),
    ("legacy_first_app_retry", FirstPinRule::Allow),
    ("returns_waiting_count", FirstPinRule::Allow),
    ("safety_copy_status", FirstPinRule::Refuse),
    ("import_safety_copy_status", FirstPinRule::Refuse),
    ("undo_last_import", FirstPinRule::Refuse),
    ("legacy_unlock_state", FirstPinRule::Allow),
    ("legacy_unlock_try", FirstPinRule::Allow),
    ("legacy_unlock_not_mine", FirstPinRule::Allow),
    ("legacy_unlock_not_now", FirstPinRule::Allow),
    ("owner_biometric_state", FirstPinRule::Allow),
    ("set_owner_biometrics", FirstPinRule::Refuse),
    ("unlock_owner_biometric", FirstPinRule::Allow),
    ("prove_device_owner", FirstPinRule::Allow),
    ("verify_owner_totp", FirstPinRule::Allow),
];

fn tin_root(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(|ch| !matches!(ch, '-' | ' ')).collect();
    bir_core::tax_profile::parse_tin_root(digits.get(..9)?).ok()
}

fn argument_root(arguments: &HostArguments, index: usize) -> Option<String> {
    tin_root(arguments.string(index).ok()?)
}

fn value_tin_root(value: &HostValue) -> Option<String> {
    match value {
        HostValue::Object(fields) => {
            for key in ["tin_root", "tin", "tin_full"] {
                if let Some((_, HostValue::Str(raw))) = fields.iter().find(|(name, _)| name == key)
                    && let Some(root) = tin_root(raw)
                {
                    return Some(root);
                }
                if key == "tin"
                    && let Some((_, HostValue::Object(parts))) =
                        fields.iter().find(|(name, _)| name == key)
                {
                    let text = ["segment1", "segment2", "segment3"]
                        .iter()
                        .map(|part| {
                            parts.iter().find_map(|(name, value)| {
                                (name == part).then_some(value.as_str()).flatten()
                            })
                        })
                        .collect::<Option<Vec<_>>>()
                        .map(|parts| parts.concat());
                    if let Some(text) = text
                        && let Some(root) = tin_root(&text)
                    {
                        return Some(root);
                    }
                }
            }
            fields
                .iter()
                .map(|(_, value)| value)
                .find_map(value_tin_root)
        }
        HostValue::Array(values) => values.iter().find_map(value_tin_root),
        _ => None,
    }
}

fn scope_here() -> Result<Option<String>, HostError> {
    crate::account_gate::client_scope()
}

fn live_database_in_use(error: &HostError) -> bool {
    const MARK: &str = "\u{1}";
    let sample =
        bir_core::db::DbError::LiveDatabaseInUse(std::path::PathBuf::from(MARK)).to_string();
    let Some((head, tail)) = sample.split_once(MARK) else {
        return false;
    };
    let message = error.message();
    message.len() >= head.len() + tail.len() && message.starts_with(head) && message.ends_with(tail)
}

fn scope_for_guard() -> Result<Option<String>, HostError> {
    match scope_here() {
        Err(error) if live_database_in_use(&error) => Err(error),
        Err(_) => Err(HostError::new(CLIENT_WRITE_REFUSED)),
        ok => ok,
    }
}

fn allow(root: &str, found: Option<String>) -> Result<(), HostError> {
    if found.as_deref() == Some(root) {
        Ok(())
    } else {
        Err(HostError::new(CLIENT_WRITE_REFUSED))
    }
}

fn cloud_sign_in_verb(name: &str) -> bool {
    matches!(
        name,
        "cloud_account_email_start"
            | "cloud_account_email_verify"
            | "cloud_account_email_resend"
            | "cloud_account_email_cancel"
            | "cloud_account_email_pending"
            | "cloud_account_session_opened"
    )
}

fn cloud_sign_out_verb(name: &str) -> bool {
    matches!(
        name,
        "cloud_account_sign_out" | "cloud_account_session_closed"
    )
}

fn cloud_server_ending_verb(name: &str) -> bool {
    matches!(
        name,
        "cloud_account_server_ended_notice"
            | "cloud_account_server_ending_notice"
            | "cloud_account_server_ending_save_done"
            | "cloud_account_server_ending_unwatch"
    )
}

fn first_pin_entry_restricted() -> bool {
    crate::owner_lock_module::first_pin_proof_required_for_open_room().is_some()
        || crate::owner_lock_module::owner_pin_reset_proof_waiting_for_open_room()
}

pub(crate) fn first_pin_allows(name: &str) -> bool {
    FIRST_PIN_RULES
        .iter()
        .find_map(|(n, rule)| (*n == name).then_some(*rule))
        .unwrap_or(FirstPinRule::Refuse)
        == FirstPinRule::Allow
}

fn first_pin_refusal() -> HostError {
    if scope_here().ok().flatten().is_some() {
        HostError::new(CLIENT_WRITE_REFUSED)
    } else {
        HostError::new("Set the owner PIN for this device first.")
    }
}

pub(crate) fn before(name: &str, arguments: &HostArguments) -> Result<(), HostError> {
    if first_pin_entry_restricted() && !first_pin_allows(name) {
        return Err(first_pin_refusal());
    }
    // Account sign-in is the way back from every signed-out state, even one whose closed room still
    // holds a client record. Inside an open client session it is not a way out: only an owner proof is.
    if cloud_sign_in_verb(name) {
        if !crate::bir_module::room_is_open() {
            return Ok(());
        }
        return match scope_for_guard()? {
            Some(_) => Err(HostError::new(CLIENT_WRITE_REFUSED)),
            None => Ok(()),
        };
    }
    // The sign-out verbs close the room themselves. Once they have, no client session is open;
    // re-reading the closed room cannot answer who started the call and must not undo it.
    if cloud_sign_out_verb(name) && !crate::bir_module::room_is_open() {
        return Ok(());
    }
    // The server-ending verbs carry no client data at all: a process-wide counter and the
    // save-handshake bookkeeping live outside every room, so reading or answering them opens
    // nothing a client is kept from. Their client refusal inside an open room is only for who
    // may drive the shell's side of the handshake; once the end's own close has removed the
    // room — and the ended notice posts only after the close — the reads, the acknowledgement
    // and the unwatch must still reach that bookkeeping.
    if cloud_server_ending_verb(name) && !crate::bir_module::room_is_open() {
        return Ok(());
    }
    let rule = RULES
        .iter()
        .find_map(|(n, rule)| (*n == name).then_some(*rule))
        .unwrap_or(Rule::Owner);
    if matches!(rule, Rule::Always | Rule::ScopedRead | Rule::Import) {
        return Ok(());
    }
    let Some(client) = scope_for_guard()? else {
        return Ok(());
    };
    // A locked owner page may use only the emailed PIN reset; the same verbs stay refused inside
    // the client's unlocked frame. Sign-out is never part of this exception.
    if matches!(
        name,
        "cloud_pin_reset_start" | "cloud_pin_reset_verify" | "cloud_pin_reset_cancel"
    ) && crate::bir_module::owner_credential_lock_up()
    {
        return Ok(());
    }
    match rule {
        Rule::Always => Ok(()),
        Rule::Owner | Rule::ScopedRead | Rule::Import => Err(HostError::new(CLIENT_WRITE_REFUSED)),
        Rule::CreateProfile => Err(HostError::new(crate::client_session::ADD_PROFILE_REFUSED)),
        Rule::OwnTin(index) => allow(&client, argument_root(arguments, index)),
        Rule::OwnTwoTins(first, second) => {
            allow(&client, argument_root(arguments, first))?;
            allow(&client, argument_root(arguments, second))
        }
        Rule::OwnDraft(index) => allow(&client, arguments.get(index).and_then(value_tin_root)),
    }
}

fn object_scoped_root(value: &HostValue) -> Option<String> {
    let HostValue::Object(fields) = value else {
        return None;
    };
    ["tin_root", "tin", "tin_full"].iter().find_map(|wanted| {
        fields
            .iter()
            .find(|(key, _)| key.as_str() == *wanted)
            .and_then(|(_, value)| match value {
                HostValue::Str(raw) => tin_root(raw),
                value => value_tin_root(value),
            })
    })
}

fn scoped_value(value: HostValue, client: &str) -> HostValue {
    match value {
        // An array of objects is a row list. Once a row is kept it is kept whole: arrays inside
        // it (years, branches, fields) are its data, never more row lists to filter away.
        HostValue::Array(values)
            if !values.is_empty()
                && values
                    .iter()
                    .all(|value| matches!(value, HostValue::Object(_))) =>
        {
            HostValue::Array(
                values
                    .into_iter()
                    .filter(|value| object_scoped_root(value).as_deref() == Some(client))
                    .collect(),
            )
        }
        // Object results can carry a row list under a key (`{ rows: [...] }`) or inside a nested
        // object. A wrapper has no TIN of its own; one object that does is a row and stays whole.
        HostValue::Object(fields)
            if object_scoped_root(&HostValue::Object(fields.clone())).is_none() =>
        {
            HostValue::Object(
                fields
                    .into_iter()
                    .map(|(key, value)| (key, scoped_value(value, client)))
                    .collect(),
            )
        }
        value => value,
    }
}

pub(crate) fn after(name: &str, _arguments: &HostArguments, mut result: HostResult) -> HostResult {
    // Account sign-in is allowed while no room is open precisely so a legacy install can be
    // claimed. Its answer is account data, never taxpayer rows, and `before` has already refused
    // it inside an open client session; do not re-read the roomless client scope afterwards.
    if cloud_sign_in_verb(name)
        || (cloud_sign_out_verb(name) && !crate::bir_module::room_is_open())
        || (!crate::bir_module::room_is_open()
            && matches!(
                name,
                "cloud_account_gate"
                    | "cloud_account_status"
                    | "cloud_account_server_ended_notice"
                    | "cloud_account_server_ending_notice"
                    | "cloud_account_server_ending_save_done"
                    | "cloud_account_server_ending_unwatch"
                    | "migration_state"
                    | "owner_lock_state"
            ))
    {
        return result;
    }
    let credential_ended_client =
        matches!(name, "verify_owner_pin" | "use_recovery_key" | "mac_login")
            && matches!(&result, Ok(HostValue::Bool(true)));
    if credential_ended_client {
        crate::bir_module::with_account_database(|db| {
            crate::client_session::clear_taxpayer_sign_in(db)?;
            Ok(())
        })?;
    }
    let client = match scope_here() {
        Ok(client) => client,
        Err(error) if live_database_in_use(&error) => return Err(error),
        Err(_) if matches!(result, Ok(HostValue::Null)) => return result,
        Err(_) => return Err(HostError::new(CLIENT_WRITE_REFUSED)),
    };
    if client.is_some() {
        result = match (name, result) {
            ("auth_state", Ok(HostValue::Object(fields))) => {
                return Ok(HostValue::Object(
                    fields
                        .into_iter()
                        .map(|(key, value)| {
                            if matches!(
                                key.as_str(),
                                "mode"
                                    | "admin_root"
                                    | "has_admin_pin"
                                    | "has_admin_totp"
                                    | "has_recovery_key"
                            ) {
                                (key, HostValue::Null)
                            } else {
                                (key, value)
                            }
                        })
                        .collect(),
                ));
            }
            ("owner_lock_state", Ok(HostValue::Object(fields))) => {
                return Ok(HostValue::Object(
                    fields
                        .into_iter()
                        .map(|(key, value)| {
                            if matches!(
                                key.as_str(),
                                "has_pin"
                                    | "has_credential"
                                    | "needs_totp"
                                    | "totp_proven"
                                    | "first_pin_proof_required"
                                    | "first_pin_proof_proven"
                                    | "recovery_key"
                                    | "device_proof"
                                    | "biometrics_on"
                                    | "set_at"
                                    | "failures"
                                    | "wait_secs"
                                    | "store_lost"
                            ) {
                                (key, HostValue::Null)
                            } else {
                                (key, value)
                            }
                        })
                        .collect(),
                ));
            }
            ("owner_biometric_state", Ok(HostValue::Object(fields))) => {
                return Ok(HostValue::Object(
                    fields
                        .into_iter()
                        .map(|(key, value)| {
                            if key == "enabled" {
                                (key, HostValue::Null)
                            } else {
                                (key, value)
                            }
                        })
                        .collect(),
                ));
            }
            ("unlock_owner_biometric", Ok(HostValue::Object(fields))) => {
                return Ok(HostValue::Object(
                    fields
                        .into_iter()
                        .map(|(key, value)| {
                            if key == "proof" && value.as_str() == Some("unavailable") {
                                (key, HostValue::Str("cancelled".into()))
                            } else {
                                (key, value)
                            }
                        })
                        .collect(),
                ));
            }
            ("cloud_account_status" | "cloud_account_gate", Ok(HostValue::Object(fields))) => {
                return Ok(HostValue::Object(
                    fields
                        .into_iter()
                        .map(|(key, value)| {
                            if matches!(key.as_str(), "email" | "user_id") {
                                (key, HostValue::Null)
                            } else {
                                (key, value)
                            }
                        })
                        .collect(),
                ));
            }
            (_, result) => result,
        }
    }
    if !matches!(
        RULES
            .iter()
            .find_map(|(n, rule)| (*n == name).then_some(*rule)),
        Some(Rule::ScopedRead)
    ) {
        return result;
    }
    match scope_here() {
        Ok(Some(client)) => result.map(|value| scoped_value(value, &client)),
        Ok(None) => result,
        Err(error) if live_database_in_use(&error) => Err(error),
        Err(_) => Err(HostError::new(CLIENT_WRITE_REFUSED)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn tin_scope_reads_roots_full_tins_and_legacy_profile_objects() {
        assert_eq!(tin_root("123456788").as_deref(), Some("123456788"));
        assert_eq!(tin_root("123-456-788-00000").as_deref(), Some("123456788"));
        let draft = HostValue::Object(vec![(
            "tin".into(),
            HostValue::Str("12345678800000".into()),
        )]);
        assert_eq!(value_tin_root(&draft).as_deref(), Some("123456788"));
        let profile = HostValue::Object(vec![(
            "tin".into(),
            HostValue::Object(vec![
                ("segment1".into(), HostValue::Str("123".into())),
                ("segment2".into(), HostValue::Str("456".into())),
                ("segment3".into(), HostValue::Str("788".into())),
                ("branch".into(), HostValue::Str("00000".into())),
            ]),
        )]);
        assert_eq!(value_tin_root(&profile).as_deref(), Some("123456788"));
    }

    #[test]
    fn first_sign_in_with_a_legacy_file_reaches_first_run_setup() {
        let scratch = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(scratch.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(scratch.path());
        std::fs::write(layout.legacy_database(), b"legacy").unwrap();
        let answer = Ok(HostValue::Str("code".into()));
        let filtered = after(
            "cloud_account_email_start",
            &HostArguments::new(vec![]),
            answer,
        );
        let session_open = before("cloud_account_session_opened", &HostArguments::new(vec![]));
        let gate = after(
            "cloud_account_gate",
            &HostArguments::new(vec![]),
            Ok(HostValue::Str("locked".into())),
        );
        let migration = after(
            "migration_state",
            &HostArguments::new(vec![]),
            Ok(HostValue::Str("offered".into())),
        );
        let server_ended = after(
            "cloud_account_server_ended_notice",
            &HostArguments::new(vec![]),
            Ok(HostValue::Number(1.0)),
        );
        bir_core::platform::set_device_dir_override(None);
        assert!(
            filtered.is_ok(),
            "the sign-in answer became the client refusal: {filtered:?}"
        );
        assert!(
            session_open.is_ok(),
            "the roomless session open became the client refusal: {session_open:?}"
        );
        assert!(
            gate.is_ok(),
            "the gate read became the client refusal: {gate:?}"
        );
        assert!(
            migration.is_ok(),
            "the migration read became the client refusal: {migration:?}"
        );
        assert!(
            server_ended.is_ok(),
            "the server-ended notice became the client refusal: {server_ended:?}"
        );
    }

    #[test]
    fn first_sign_in_with_a_room_row_not_yet_open_reaches_first_run_setup() {
        // The read turn, as the ephemeral-database tests hold it: a parallel test that opens a
        // real room process-wide waits for this check, so room_is_open() can't flip true under
        // it and make the closed-room assertions pass for the wrong reason.
        let _turn = bir_core::db::room_path_test_read();
        let scratch = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(scratch.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(scratch.path());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        let store = bir_core::rooms::DeviceStore::open(&layout).unwrap();
        let room = bir_core::rooms::room_id_for("https://api.buwiz.com", "user-1");
        store
            .add_room(&bir_core::rooms::RoomRecord {
                room_id: room,
                origin: "https://api.buwiz.com".into(),
                user_id: "user-1".into(),
                email: None,
                created_at: "2026-12-02T00:00:00+00:00".into(),
                from_legacy: false,
                practice: false,
            })
            .unwrap();
        drop(store);
        let session_open = before("cloud_account_session_opened", &HostArguments::new(vec![]));
        let lock_state = after(
            "owner_lock_state",
            &HostArguments::new(vec![]),
            Ok(HostValue::Object(vec![(
                "room_open".into(),
                HostValue::Bool(false),
            )])),
        );
        let ending_reads = [
            "cloud_account_server_ended_notice",
            "cloud_account_server_ending_notice",
            "cloud_account_server_ending_save_done",
            "cloud_account_server_ending_unwatch",
        ]
        .into_iter()
        .map(|verb| (verb, before(verb, &HostArguments::new(vec![]))))
        .collect::<Vec<_>>();
        bir_core::platform::set_device_dir_override(None);
        assert!(
            session_open.is_ok(),
            "the first sign-in was refused as a client before its room opened: {session_open:?}"
        );
        assert!(
            lock_state.is_ok(),
            "the first-run lock read was refused as a client before its room opened: {lock_state:?}"
        );
        for (verb, call) in ending_reads {
            assert!(
                call.is_ok(),
                "{verb} was refused with its room closed, the state a server-ended close leaves: {call:?}"
            );
        }
    }

    /// This sign-out test exercises the process-wide room session. Run its body in a child
    /// process, as the neighbouring lock tests do, so closing that session can never sign out or
    /// re-scope unrelated tests sharing this test binary.
    fn isolated_room_test(name: &str, body: impl FnOnce()) {
        const CHILD: &str = "BIR_CLIENT_SCOPE_ROOM_TEST_CHILD";
        if std::env::var_os(CHILD).is_some_and(|running| running == name) {
            body();
            return;
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("client_scope::tests::{name}"),
                "--nocapture",
            ])
            .env(CHILD, name)
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env_remove("BIR_SFTP_LIVE")
            .status()
            .unwrap();
        assert!(status.success(), "{name}: the child failed");
    }

    #[test]
    fn an_owner_sign_out_is_not_refused_after_it_closes_the_room() {
        isolated_room_test(
            "an_owner_sign_out_is_not_refused_after_it_closes_the_room",
            || {
                let _turn = crate::open_room::room_test_turn();
                let scratch = tempfile::tempdir().unwrap();
                bir_core::platform::set_device_dir_override(Some(scratch.path().to_path_buf()));
                let layout = bir_core::rooms::Layout::at(scratch.path());
                std::fs::create_dir_all(layout.device_dir()).unwrap();
                let origin = "https://api.buwiz.test";
                let room_id = bir_core::rooms::room_id_for(origin, "owner-sign-out");
                let store = bir_core::rooms::DeviceStore::open(&layout).unwrap();
                store
                    .add_room(&bir_core::rooms::RoomRecord {
                        room_id: room_id.clone(),
                        origin: origin.into(),
                        user_id: "owner-sign-out".into(),
                        email: None,
                        created_at: "2026-12-03T00:00:00+00:00".into(),
                        from_legacy: false,
                        practice: false,
                    })
                    .unwrap();
                drop(store);
                let claim = bir_core::legacy_claim::LegacyClaim::at(layout.clone()).unwrap();
                let started = claim.start(&bir_core::legacy_claim::Claimant {
                    server_url: origin.into(),
                    user_id: "owner-sign-out".into(),
                    email: None,
                    practice: false,
                });
                assert!(
                    matches!(started, bir_core::legacy_claim::Start::Nothing),
                    "the scratch device has nothing to claim: {started:?}"
                );
                let (_handle, _generation) = crate::session::open_room_in_place_for_test(
                    &layout,
                    room_id,
                    "owner-sign-out".into(),
                    origin.into(),
                )
                .unwrap();
                assert!(
                    before("cloud_account_sign_out", &HostArguments::new(vec![])).is_ok(),
                    "the owner may start the sign-out"
                );

                crate::session::close(crate::session::Reason::SignOut);
                let second_before = before("cloud_account_sign_out", &HostArguments::new(vec![]));
                let closed_before =
                    before("cloud_account_session_closed", &HostArguments::new(vec![]));
                let answer = after(
                    "cloud_account_sign_out",
                    &HostArguments::new(vec![]),
                    Ok(HostValue::Null),
                );
                bir_core::platform::set_device_dir_override(None);
                assert!(
                    second_before.is_ok(),
                    "the async guard re-entered after the room closed and refused the owner: {second_before:?}"
                );
                assert!(
                    closed_before.is_ok(),
                    "the synchronous close hook was refused after it closed the room: {closed_before:?}"
                );
                assert!(
                    answer.is_ok(),
                    "the successful sign-out became the client refusal after the room closed: {answer:?}"
                );
            },
        );
    }

    #[test]
    fn a_client_sign_in_cannot_open_an_owner_session_or_call_an_owner_verb() {
        crate::bir_module::use_ephemeral_database();
        crate::bir_module::with_database(|db| {
            crate::client_session::record_taxpayer_sign_in(db, "123456788")
        })
        .unwrap();
        let session_open = before("cloud_account_session_opened", &HostArguments::new(vec![]));
        let owner_verb = before("cloud_account_sign_out", &HostArguments::new(vec![]));
        assert_eq!(
            session_open.as_ref().err().map(|error| error.to_string()),
            Some(CLIENT_WRITE_REFUSED.into()),
            "a client reached the owner-session verb: {session_open:?}"
        );
        assert_eq!(
            owner_verb.as_ref().err().map(|error| error.to_string()),
            Some(CLIENT_WRITE_REFUSED.into()),
            "a client reached an owner verb: {owner_verb:?}"
        );
        for verb in [
            "cloud_account_server_ended_notice",
            "cloud_account_server_ending_notice",
            "cloud_account_server_ending_save_done",
            "cloud_account_server_ending_unwatch",
        ] {
            let call = before(verb, &HostArguments::new(vec![]));
            assert_eq!(
                call.as_ref().err().map(|error| error.to_string()),
                Some(CLIENT_WRITE_REFUSED.into()),
                "a client reached {verb} inside its open room: {call:?}"
            );
        }
    }

    #[test]
    fn a_client_cannot_start_an_owner_pin_reset() {
        crate::bir_module::use_ephemeral_database();
        crate::bir_module::with_database(|db| {
            crate::client_session::record_taxpayer_sign_in(db, "123456788")
        })
        .unwrap();
        let reset = before("cloud_pin_reset_start", &HostArguments::new(vec![]));
        assert_eq!(
            reset.as_ref().err().map(|error| error.to_string()),
            Some(CLIENT_WRITE_REFUSED.into()),
            "a client reached the PIN-reset start verb: {reset:?}"
        );
    }

    #[test]
    fn a_client_still_cannot_read_the_account_identity_from_the_gate() {
        crate::bir_module::use_ephemeral_database();
        crate::bir_module::with_database(|db| {
            crate::client_session::record_taxpayer_sign_in(db, "123456788")
        })
        .unwrap();
        let answer = Ok(HostValue::Object(vec![
            ("email".into(), HostValue::Str("owner@example.com".into())),
            ("user_id".into(), HostValue::Str("user-1".into())),
            ("unlocked".into(), HostValue::Bool(true)),
        ]));
        let filtered = after("cloud_account_gate", &HostArguments::new(vec![]), answer).unwrap();
        let HostValue::Object(fields) = filtered else {
            panic!("the gate answer stays an object");
        };
        assert!(
            fields
                .iter()
                .any(|(key, value)| key == "email" && matches!(value, HostValue::Null))
        );
        assert!(
            fields
                .iter()
                .any(|(key, value)| key == "user_id" && matches!(value, HostValue::Null))
        );
    }

    fn scoped_rows_after(rows: HostValue) -> HostValue {
        crate::bir_module::use_ephemeral_database();
        crate::bir_module::with_database(|db| {
            crate::client_session::record_taxpayer_sign_in(db, "123456788")
        })
        .unwrap();
        after("list_deadlines", &HostArguments::new(vec![]), Ok(rows)).unwrap()
    }

    #[test]
    fn strict_scoped_reads_drop_elements_without_a_tin() {
        let rows = HostValue::Array(vec![
            HostValue::Object(vec![("name".into(), HostValue::Str("shapeless".into()))]),
            HostValue::Object(vec![
                ("tin_root".into(), HostValue::Str("123456788".into())),
                ("name".into(), HostValue::Str("own".into())),
            ]),
        ]);
        let HostValue::Array(filtered) = scoped_rows_after(rows) else {
            panic!("an array stays an array");
        };
        assert_eq!(filtered.len(), 1);
        assert!(
            matches!(&filtered[0], HostValue::Object(fields) if fields.iter().any(|(key, value)| key == "name" && value.as_str() == Some("own")))
        );
    }

    #[test]
    fn every_scoped_list_drops_rows_without_a_tin_for_a_client() {
        let rows = HostValue::Array(vec![
            HostValue::Object(vec![("name".into(), HostValue::Str("owner only".into()))]),
            HostValue::Object(vec![
                ("tin_root".into(), HostValue::Str("123456788".into())),
                ("name".into(), HostValue::Str("client".into())),
            ]),
        ]);
        let scoped = scoped_rows_after(rows);
        let HostValue::Array(rows) = scoped else {
            panic!("array")
        };
        assert_eq!(
            rows.len(),
            1,
            "the row without a TIN is dropped even when nothing carries scope"
        );
        let all_scopeless = scoped_rows_after(HostValue::Array(vec![HostValue::Object(vec![(
            "name".into(),
            HostValue::Str("owner only".into()),
        )])]));
        assert_eq!(all_scopeless, HostValue::Array(vec![]));
    }

    #[test]
    fn object_results_have_their_nested_row_lists_scoped() {
        let result = HostValue::Object(vec![(
            "page".into(),
            HostValue::Object(vec![(
                "rows".into(),
                HostValue::Array(vec![
                    HostValue::Object(vec![
                        ("tin_root".into(), HostValue::Str("999999999".into())),
                        ("name".into(), HostValue::Str("other".into())),
                    ]),
                    HostValue::Object(vec![
                        ("tin_root".into(), HostValue::Str("123456788".into())),
                        ("name".into(), HostValue::Str("client".into())),
                    ]),
                ]),
            )]),
        )]);
        let scoped = scoped_rows_after(result);
        let text = format!("{scoped:?}");
        assert!(text.contains("client"));
        assert!(!text.contains("other"), "{text}");
    }

    #[test]
    fn scoped_rows_keep_their_nested_arrays_whole() {
        let nested = HostValue::Array(vec![
            HostValue::Object(vec![("name".into(), HostValue::Str("nested".into()))]),
            HostValue::Str("scalar".into()),
        ]);
        let rows = HostValue::Array(vec![HostValue::Object(vec![
            ("tin_root".into(), HostValue::Str("123456788".into())),
            ("items".into(), nested.clone()),
        ])]);
        let HostValue::Array(scoped) = scoped_rows_after(rows) else {
            panic!("an array stays an array");
        };
        let HostValue::Object(row) = &scoped[0] else {
            panic!("the client row stays an object");
        };
        assert_eq!(
            row.iter().find(|(key, _)| key == "items"),
            Some(&("items".into(), nested))
        );
    }

    #[test]
    fn migration_try_again_is_not_refused_to_a_client_on_the_blocked_page() {
        crate::bir_module::use_ephemeral_database();
        crate::bir_module::with_database(|db| {
            crate::client_session::record_taxpayer_sign_in(db, "123456788")
        })
        .unwrap();
        before("migration_try_again", &HostArguments::new(vec![])).unwrap();
    }

    #[test]
    fn the_client_scope_table_is_two_way_with_the_exported_bir_verbs() {
        let module = crate::bir_module::module();
        let registered = module.function_names().into_iter().collect::<BTreeSet<_>>();
        let ruled = RULES.iter().map(|(name, _)| *name).collect::<BTreeSet<_>>();
        for name in &registered {
            assert!(ruled.contains(name), "{name} has no client-scope rule");
        }
        for name in &ruled {
            assert!(
                registered.contains(name),
                "{name} has a client-scope rule but is not an exported bir verb"
            );
        }
        assert_eq!(
            ruled.len(),
            RULES.len(),
            "a verb appears twice in the client-scope table"
        );
        let first_pin = FIRST_PIN_RULES
            .iter()
            .map(|(name, _)| *name)
            .collect::<BTreeSet<_>>();
        for name in &registered {
            assert!(first_pin.contains(name), "{name} has no first-PIN rule");
        }
        for name in &first_pin {
            assert!(
                registered.contains(name),
                "{name} has a first-PIN rule but is not an exported bir verb"
            );
        }
        assert_eq!(
            first_pin.len(),
            FIRST_PIN_RULES.len(),
            "a verb appears twice in the first-PIN table"
        );
    }
}
