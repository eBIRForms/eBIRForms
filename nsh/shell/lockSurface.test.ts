import { expect, test } from "nsh/test";
import { bir, WRAPPED } from "../bir/functions";
import { createDemoTaxpayer, DEMO } from "../bir/testing";

// Verbs that must still answer behind the lock because they ARE the lock, sign-in, migration, or computer state.
// Every newly wrapped verb is a room verb until this set deliberately says otherwise, so adding one fails below.
const DATALESS = new Set([
  "agent_take",
  "forms_catalog",
  "list_rdos",
  "list_zip_codes",
  "screen_forms_index",
  "tax_year_bounds",
  "auth_state",
  "cloud_account_email_cancel",
  "cloud_account_email_pending",
  "cloud_account_email_resend",
  "cloud_account_email_start",
  "cloud_account_email_verify",
  "cloud_account_gate",
  "cloud_account_refresh",
  "cloud_account_session_closed",
  "cloud_account_session_opened",
  "cloud_account_server_ended_notice",
  "cloud_account_server_ending_notice",
  "cloud_account_server_ending_save_done",
  "cloud_account_server_ending_unwatch",
  "cloud_account_sign_out",
  "cloud_account_status",
  "cloud_pin_reset_cancel",
  "cloud_pin_reset_start",
  "cloud_pin_reset_verify",
  "dismiss_update",
  "install_update",
  "legacy_unlock_not_mine",
  // Dismisses the migration unlock page, which the shell can surface behind the owner lock (migrationSeenBehindOwnerLock); clears only the session's offer note, never room data.
  "legacy_unlock_not_now",
  "legacy_unlock_state",
  "legacy_unlock_try",
  "client_handoff_state",
  "lock_now",
  "mac_login",
  "migration_offer_answer",
  "migration_state",
  "migration_try_again",
  "open_taxpayer_with_admin_pin",
  "open_taxpayer_with_admin_totp",
  "owner_biometric_state",
  "owner_lock_state",
  "prove_device_owner",
  "returns_waiting_count",
  "safety_copy_status",
  "set_owner_pin",
  "sign_in_taxpayer_pin",
  "sign_in_taxpayer_totp",
  "unlock_owner_biometric",
  "shell_set_chrome",
  "system_info",
  "test_handoff_upload",
  "update_status",
  "use_recovery_key",
  "verification_qr_svg",
  "verify_admin_pin",
  "verify_admin_totp",
  "verify_owner_pin",
  "verify_owner_totp",
  "verify_taxpayer_pin",
  "verify_taxpayer_totp",
]);

const ROOM = new Set([
  "account_access_requests",
  "account_invites",
  "account_tins",
  "activate_tin",
  "add_tax_year",
  "annual_return_conflicts",
  "apply_setup",
  "answer_access_request",
  "archive_background_job",
  "as_needed_forms",
  "ask_to_file",
  "cancel_queued",
  "change_owner",
  "change_to_helpdesk",
  "check_inbox_now",
  "check_mail",
  "connect_inbox_oauth",
  "copy_setup_from",
  "create_branch",
  "create_recovery_key",
  "create_taxpayer",
  "create_template_from_latest",
  "create_template_from_return",
  "create_verification_handoff",
  "create_verify_tin",
  "deadlines_between",
  "delete_background_job",
  "delete_form_template",
  "delete_setup",
  "delete_taxpayer",
  "delete_verification_paper",
  "disconnect_inbox_oauth",
  "export_profile",
  "fetch_account_confirmation",
  "generate_totp_secret",
  "get_form_draft",
  "get_setting",
  "grant_send",
  "import_archive",
  "import_safety_copy_status",
  "inbox_state",
  "income_tax_election_readiness",
  "job_log_tail",
  "legacy_first_app_retry",
  "legacy_import",
  "legacy_scan_cancel",
  "legacy_scan_folder",
  "legacy_scan_standard",
  "legacy_standard_folders",
  "list_background_jobs",
  "list_form_templates",
  "list_account_confirmations",
  "list_legacy_filed_returns",
  "list_mail",
  "list_returns",
  "list_send_grants",
  "list_setups",
  "list_tax_years",
  "list_taxpayers",
  "mail_state",
  "mail_waiting",
  "mark_mail_read",
  "move_branch_code",
  "move_taxpayer_tin",
  "open_account_confirmation",
  "open_mail_letter",
  "poll_verification_handoff",
  "profile_details_merge_apply",
  "profile_details_notice_seen",
  "profile_details_state",
  "pull_device_filings",
  "purge_archived_jobs",
  "queue_form_draft",
  "record_income_tax_election",
  "record_screen_log",
  "replace_verification_profile",
  "resolve_unknown_send",
  "revoke_send",
  "save_form_draft",
  "save_setup",
  "screen_form_amend",
  "screen_form_cancel_queue",
  "screen_form_check_notice",
  "screen_form_filed_original",
  "screen_form_fill",
  "screen_form_forget_inline_clearances",
  "screen_form_notes_seen",
  "screen_form_open",
  "screen_form_preview_sync",
  "screen_form_print",
  "screen_form_print_sample",
  "screen_form_profile_asked",
  "screen_form_queue",
  "screen_form_queue_check",
  "screen_form_receipt_answer",
  "screen_form_remove_row",
  "screen_form_sample",
  "screen_form_sample_period",
  "screen_form_save",
  "screen_form_save_to_profile",
  "screen_form_schema",
  "screen_form_use_profile",
  "screen_form_validate",
  "set_admin_pin",
  "set_client_handoff",
  "set_client_pin",
  "set_owner_biometrics",
  "set_admin_totp",
  "set_auto_update_download",
  "set_global_hotkey",
  "set_inbox_app_password",
  "set_inbox_tracking",
  "set_log_retention",
  "set_setting",
  "set_taxpayer_archived",
  "set_taxpayer_pin",
  "set_taxpayer_totp",
  "set_template_stop",
  "set_year_facts",
  "set_yearly_forms",
  "setup_helpdesk",
  "setup_solo",
  "suggest_next_branch_code",
  "taxpayer_auth",
  "tax_types_for_year",
  "test_sharing",
  "test_inbox_connection",
  "test_set_verification_state",
  "undo_last_import",
  "update_branch",
  "update_taxpayer",
  "welcome_first_time",
  "verification_profile",
  "year_facts",
  "yearly_forms",
]);

async function answered(name: string): Promise<boolean> {
  try {
    const value = (bir as unknown as Record<string, (...args: unknown[]) => unknown>)[name]();
    if (value instanceof Promise) {
      let slow = false;
      const answer = await Promise.race([
        value.then(
          () => "answered",
          () => "refused",
        ),
        new Promise<"slow">((done) => setTimeout(() => {
          slow = true;
          done("slow");
        }, 300)),
      ]);
      if (answer === "slow") return true;
      return answer === "answered";
    }
    return true;
  } catch {
    return false;
  }
}

test("every exported room verb refuses while the room is locked", async () => {
  createDemoTaxpayer();
  bir.setup_solo(DEMO.tinRoot.replaceAll("-", ""));
  bir.set_taxpayer_pin(DEMO.tinRoot.replaceAll("-", ""), "1234");
  expect(bir.lock_now()).toBe(true);

  const names = WRAPPED.map(({ name }) => name);
  const unclassified = names.filter((name) => !DATALESS.has(name) && !ROOM.has(name));
  expect(unclassified).toEqual([]);

  const opened: string[] = [];
  for (const name of names) {
    if (ROOM.has(name) && (await answered(name))) opened.push(name);
  }
  expect(opened).toEqual([]);

  // The notice read mounts the watch and the acknowledgement finishes its save: both must answer while the close's
  // own gate has the room locked, or the host would wait its whole grace for an answer that could never come.
  const notice = await bir.cloud_account_server_ending_notice("lock-surface-test");
  expect(typeof notice).toBe("number");
  await bir.cloud_account_server_ending_save_done("lock-surface-test", notice);
  await bir.cloud_account_server_ending_unwatch("lock-surface-test");
  expect(typeof (await bir.cloud_account_server_ended_notice())).toBe("number");
}, 60_000);

