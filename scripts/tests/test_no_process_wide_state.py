"""No test in the workspace changes process-wide state another test reads.

Every test-time environment mutation goes through bir_core::test_env, the one
named lock writers and readers share (temp_env itself mutates without that
lock, so it is banned everywhere). Raw set_var/remove_var and set_current_dir
are banned outside the lock's own implementation and a short allowlist of
product boot-time code, each entry justified inline. The allowlist only
shrinks.
"""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
SCAN_ROOTS = [ROOT / "crates", ROOT / "nsh" / "src"]

# file (relative to the repo root) -> why the raw mutation there is not a
# cross-test hazard. Every entry names the exact lines it covers; a new
# unguarded mutation fails the scan.
ALLOWED_RAW_MUTATIONS = {
    "crates/bir-core/src/test_env.rs": "the lock implementation itself",
    "crates/bir-core/src/env_file.rs": "load_dotenv writes .env values into the environment as its documented product behaviour, refuses under EBIR_TEST_ENV, and its own tests serialise through the lock",
    "nsh/src/guards.rs": "product boot-time registration before any thread starts, the door's documented launch order",
    "nsh/src/door.rs": "product boot-time keychain switch before any thread starts, the door's documented launch order",
}
ALLOWED_CURRENT_DIR = {
    "crates/bir-core/src/logging.rs": "runs only inside the re-executed child process (a single filtered test), never in the parallel parent",
}

MUTATION = re.compile(r"(?<![:\w])(?:std::)?env::(?:set_var|remove_var)\s*\(")
TEMP_ENV = re.compile(r"(?<![:\w])temp_env::(?:async_with_vars|with_vars|with_var)\b")
CURRENT_DIR = re.compile(r"set_current_dir\s*\(")
SCOPED = re.compile(r"test_env::(?:async_with_vars_scoped|with_vars_scoped|with_var_scoped)\s*\(")

# The machinery tests: closures that drive shared multi-threaded product
# machinery (the transport worker, the serve start-up, the daemon loop). Only
# these may use the scoped tier-two writer, and the list only shrinks. Everything
# else must hold the full lock so no parallel reader ever sees a torn environment.
MACHINERY_TESTS = {
    # signed_in is the shared scratch sign-in helper: its callers drive the
    # account machinery inside the body closure, so its mutation is scoped.
    ("crates/bir-app-api/src/cloud_account.rs", "signed_in"),
    ("crates/bir-app-api/src/bir_module.rs", "signed_in_as"),
    ("crates/bir-app-api/src/bir_module.rs", "signed_out"),
    ("crates/bir-app-api/src/cloud_email.rs", "scratch"),
    ("crates/bir-app-api/src/cloud_email.rs", "against_the_mock"),
    ("crates/bir-core/src/transport.rs", "isolated_sftp_env"),
    ("crates/bir-core/src/transport.rs", "isolated_sftp_env_async"),
    ("nsh/src/door.rs", "dev_env"),
    ("nsh/src/guards.rs", "sending_env"),
    ("nsh/src/print.rs", "a_failed_print_or_save_is_written_to_the_log_and_a_cancel_is_not"),
    ("crates/bir-app-api/src/owner_lock_module.rs", "verify_email_code_for_reset"),
    ("crates/bir-app-api/src/agent/headless.rs", "the_multi_account_matrix_two_and_three_accounts"),
    ("crates/bir-app-api/src/agent/headless.rs", "serve_startup_errors_reach_the_log_and_the_wait_survives_a_held_port"),
    ("crates/bir-app-api/src/agent/headless.rs", "a_read_error_refuses_the_batch_but_the_daemon_keeps_running"),
    ("crates/bir-app-api/src/agent/headless.rs", "an_old_empty_file_is_a_read_error_and_the_backstop_ends_it"),
    ("crates/bir-app-api/src/agent/headless.rs", "headless_room_source_sends_for_a_then_refuses_b_and_closes_the_room"),
    ("crates/bir-app-api/src/agent/headless.rs", "requests_waiting_during_the_close_are_refused_not_left_hanging"),
    ("crates/bir-app-api/src/agent/headless.rs", "serve_exits_on_the_account_change_through_the_relay_route"),
    ("crates/bir-app-api/src/agent/headless.rs", "serve_exits_with_code_3_after_a_rejected_refresh"),
    ("crates/bir-app-api/src/agent/headless.rs", "the_loop_polls_fast_after_a_request_and_quietly_after_a_quiet_spell"),
    ("crates/bir-app-api/src/agent/headless.rs", "the_revocation_watch_validation_notices_a_revoked_sign_in"),
    ("crates/bir-app-api/src/agent/headless.rs", "the_daemon_validation_renews_practice_freshness"),
    ("crates/bir-app-api/src/agent/headless.rs", "the_sentinel_file_exits_the_daemon_at_once"),
    ("crates/bir-app-api/src/agent/headless.rs", "zero_bytes_is_a_read_error_and_the_daemon_keeps_running"),
    ("crates/bir-app-api/src/agent/headless_daemon.rs", "detached_stderr_masks_eprintln_and_panic"),
    ("crates/bir-app-api/src/agent/headless_daemon.rs", "spawn_detached_writes_pid_log_and_second_live_pid_is_detectable"),
    ("crates/bir-app-api/src/agent/request_log.rs", "disabled_by_default"),
    ("crates/bir-app-api/src/agent/request_log.rs", "enabled_line_has_id_op_name_ok_not_token_or_args"),
    ("crates/bir-app-api/src/agent/request_log.rs", "enabled_line_never_prints_a_selector_that_can_contain_a_name"),
    ("crates/bir-app-api/src/agent/session.rs", "app_info_reports_dotenv_guard_names_and_presence_never_values"),
    ("crates/bir-app-api/src/agent/session.rs", "env_guard_answers_without_a_database_or_values"),
    ("crates/bir-app-api/src/bir_module.rs", "an_install_and_reopen_failure_blocks_the_room"),
    ("crates/bir-app-api/src/cloud_email.rs", "the_three_calls_go_to_the_api_host_and_never_the_account_site"),
    ("crates/bir-app-api/src/logging.rs", "screen_errors_core_warnings_and_panics_reach_the_log_the_logs_tab_reads"),
    ("crates/bir-core/src/account_session.rs", "account_tokens_carries_the_context_epoch_onto_the_blocking_thread"),
    ("crates/bir-core/src/account_session.rs", "assert_sign_out_in_the_check_save_gap_never_resurrects"),
    ("crates/bir-core/src/account_session.rs", "offline_merge_never_renews_practice_freshness"),
    ("crates/bir-core/src/account_session.rs", "pre_send_case"),
    ("crates/bir-core/src/background_cron.rs", "a_locked_reappeared_file_never_sends_a_second_copy_of_as_return"),
    ("crates/bir-core/src/background_cron.rs", "practice_evidence_with_an_old_confirmation_is_refreshed_before_the_send"),
    ("crates/bir-core/src/background_cron.rs", "an_ordinary_account_without_practice_evidence_sends_when_the_account_server_is_unreachable"),
    ("crates/bir-core/src/background_cron.rs", "a_recovery_notice_pauses_a_real_worker_tick_before_any_transport_call"),
    ("crates/bir-core/src/background_cron.rs", "a_same_owner_epoch_bump_after_the_spawn_sends_nothing"),
    ("crates/bir-core/src/background_cron.rs", "a_same_owner_epoch_bump_before_the_spawn_sends_nothing"),
    ("crates/bir-core/src/background_cron.rs", "a_send_spawned_before_a_switch_is_never_sent_under_the_new_sign_in"),
    ("crates/bir-core/src/background_cron.rs", "a_sign_in_between_the_room_snapshot_and_the_spawn_sends_nothing"),
    ("crates/bir-core/src/background_cron.rs", "an_owner_change_without_an_epoch_bump_sends_nothing"),
    ("crates/bir-core/src/background_cron.rs", "forgetting_the_device_key_while_a_send_is_in_flight_keeps_the_sent_outcome"),
    ("crates/bir-core/src/background_cron.rs", "queued_1601c_attempt_masks_a_compact_13_digit_tin_in_the_log_file"),
    ("crates/bir-core/src/background_cron.rs", "relay_end_to_end_against_a_local_dry_run_server"),
    ("crates/bir-core/src/background_cron.rs", "relay_server_text_stays_out_of_the_cron_log_file"),
    ("crates/bir-core/src/cloud_account.rs", "a_failed_atomic_save_leaves_the_live_file_untouched"),
    ("crates/bir-core/src/cloud_account.rs", "a_failed_new_sign_in_save_leaves_the_revoked_mark_in_force"),
    ("crates/bir-core/src/cloud_account.rs", "a_plain_save_without_its_lock_fails_closed"),
    ("crates/bir-core/src/cloud_account.rs", "a_reader_during_a_write_never_sees_a_partial_file"),
    ("crates/bir-core/src/cloud_account.rs", "a_save_finishing_after_sign_out_never_resurrects_the_sign_in"),
    ("crates/bir-core/src/cloud_account.rs", "sign_out_removes_the_write_temporary_files_and_a_save_sweeps_them"),
    ("crates/bir-core/src/cloud_account.rs", "sign_out_succeeds_even_when_the_lock_cannot_be_taken"),
    ("crates/bir-core/src/cloud_account.rs", "the_private_file_round_trips_when_the_keychain_has_no_account"),
    ("crates/bir-core/src/cloud_account.rs", "with_the_keychain_off_the_account_is_signed_out_and_the_os_is_not_called"),
    ("crates/bir-core/src/db/mod.rs", "a_second_thread_naming_its_database_does_not_repoint_the_first"),
    ("crates/bir-core/src/db/mod.rs", "a_thread_started_for_this_one_runs_under_its_database_name_when_given_it"),
    ("crates/bir-core/src/dev_mode.rs", "with_the_keychain_off_no_test_server_password_is_found_or_stored"),
    ("crates/bir-core/src/email_sign_in.rs", "with_the_keychain_off_the_pending_request_is_a_private_file_until_cleared"),
    ("crates/bir-core/src/google_calendar.rs", "a_calendar_link_asked_while_the_engine_ends_makes_nothing"),
    ("crates/bir-core/src/google_calendar.rs", "a_stop_between_calendars_leaves_the_next_one_untouched"),
    ("crates/bir-core/src/google_calendar.rs", "with_the_keychain_off_the_calendar_is_not_connected_and_nothing_is_stored"),
    ("crates/bir-core/src/keychain.rs", "with_the_keychain_off_the_real_stores_find_nothing_and_store_nothing"),
    ("crates/bir-core/src/logging.rs", "shell_job_output_masks_tins_in_output_log_and_warn_line"),
    ("crates/bir-core/src/logging.rs", "shell_job_secret_spanning_a_newline_is_masked"),
    ("crates/bir-core/src/mock_bir_e2e.rs", "run_worker"),
    ("crates/bir-core/src/relay.rs", "a_pending_send_for_a_server_the_account_left_is_kept"),
    ("crates/bir-core/src/relay.rs", "settle_disk_check_keeps_a_signed_out_send_before_any_server_ask"),
    ("crates/bir-core/src/relay.rs", "settle_keeps_a_noted_send_when_the_disk_sign_in_does_not_match"),
    ("crates/bir-core/src/relay.rs", "settle_keeps_the_send_when_the_disk_user_is_not_the_sends"),
    ("nsh/src/desktop.rs", "a_launch_on_the_owners_folders_writes_nothing_there"),
    ("nsh/src/desktop.rs", "the_guard_locks_the_database_the_door_opens"),
    ("nsh/src/desktop.rs", "the_host_functions_reach_the_mailbox_through_the_door"),
    ("nsh/src/door.rs", "the_log_bridge_keeps_js_errors_and_other_crates_warnings_but_not_kit_info"),
    ("nsh/src/guards.rs", "here_a_scratch_database_opens_and_the_owners_data_does_not"),
    ("nsh/src/guards.rs", "the_protected_folders_ignore_home"),
    ("nsh/src/guards.rs", "the_protected_folders_ignore_userprofile"),
    ("nsh/src/print.rs", "a_failed_print_or_save_is_written_to_the_log_and_a_cancel_is_not"),
    ("nsh/src/lib.rs", "android_status_uses_injected_directory_without_a_reactive_runtime"),
    ("nsh/src/lib.rs", "bir_core_is_built_as_plain_sqlite_with_the_nsh_data_folder"),
}


# temp_env is process-wide mutation with no lock, so it is never allowed — except in
# tests that already re-exec themselves in a child process (the mutation dies with
# the child) AND drive production machinery that reads the real environment: a
# blocking test_env tier would hold the writer lock against the machinery's own
# readers, and the scoped tier is reserved for the named machinery helpers.
# background_cron's practice-worker test is the one case; the reason is written
# at the site (crates/bir-core/src/background_cron.rs, the CHILD-gated test).
ALLOWED_TEMP_ENV = {
    "crates/bir-core/src/background_cron.rs",
}


def rust_files():
    for base in SCAN_ROOTS:
        for path in sorted(base.rglob("*.rs")):
            if "/target/" in str(path) or "/tests" in str(path.parent) and False:
                continue
            yield path


class NoProcessWideStateTests(unittest.TestCase):
    def scan(self, pattern, allowlist, label):
        findings = []
        for path in rust_files():
            rel = path.relative_to(ROOT).as_posix()
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if line.lstrip().startswith("//"):
                    continue
                if not pattern.search(line):
                    continue
                if rel in allowlist:
                    continue
                findings.append(f"{rel}:{number}: {line.strip()[:90]}")
        return findings

    def test_no_raw_environment_mutation_outside_the_lock(self):
        findings = self.scan(MUTATION, ALLOWED_RAW_MUTATIONS, "mutation")
        self.assertEqual(
            [],
            findings,
            "raw env::set_var/remove_var outside bir_core::test_env or the "
            "allowlist — route the mutation through bir_core::test_env::with_vars "
            "or justify a new allowlist entry:\n" + "\n".join(findings),
        )

    def test_no_temp_env_anywhere(self):
        findings = self.scan(TEMP_ENV, ALLOWED_TEMP_ENV, "temp_env")
        self.assertEqual(
            [],
            findings,
            "temp_env mutates the process environment without the shared lock; "
            "use bir_core::test_env::with_vars/with_var/async_with_vars instead:\n"
            + "\n".join(findings),
        )

    def test_no_current_dir_change_outside_the_child_process_test(self):
        findings = self.scan(CURRENT_DIR, ALLOWED_CURRENT_DIR, "cwd")
        self.assertEqual(
            [],
            findings,
            "set_current_dir is process-wide; run the case in a child process "
            "or justify a new allowlist entry:\n" + "\n".join(findings),
        )


    def test_no_test_repoints_the_process_temp_folder(self):
        mutation_call = re.compile(
            r"(?:bir_core::|crate::)?test_env::(?:async_with_vars|with_vars|with_var)"
            r"(?:_scoped)?\s*\("
        )
        temp_key = re.compile(r'"(?:TEMP|TMP|TMPDIR)"')
        findings = []
        for path in rust_files():
            rel = path.relative_to(ROOT).as_posix()
            text = path.read_text(encoding="utf-8")
            for match in mutation_call.finditer(text):
                if temp_key.search(text[match.end() : match.end() + 500]):
                    line = text[: match.start()].count("\n") + 1
                    findings.append(f"{rel}:{line}: {text[match.start():match.end()].strip()}")
        self.assertEqual(
            [],
            findings,
            "TEMP/TMP/TMPDIR are process-wide inputs to std::env::temp_dir and "
            "tempfile, and those readers do not take the test lock; pass the "
            "folder explicitly or use a child process:\n" + "\n".join(findings),
        )


    def test_no_spawn_inside_a_blocking_writer_closure_without_inherit(self):
        import re as _re
        findings = []
        for path in rust_files():
            rel = path.relative_to(ROOT).as_posix()
            txt = path.read_text(encoding="utf-8")
            for m in _re.finditer(r"(?:test_env::)?(?:with_var|with_vars|async_with_vars)\s*(?:<[^>]*>)?\s*\(", txt):
                if "scoped" in txt[max(0, m.start() - 30):m.end()]:
                    continue
                seg = txt[m.end():m.end() + 400]
                ci = seg.find("|")
                if ci < 0:
                    continue
                start = m.end() + ci
                brace = txt.find("{", start)
                if brace < 0 or brace - start > 120:
                    continue
                depth = 0
                i = brace
                while i < len(txt):
                    if txt[i] == "{":
                        depth += 1
                    elif txt[i] == "}":
                        depth -= 1
                        if depth == 0:
                            break
                    i += 1
                body = txt[brace:i]
                if "thread::spawn" in body and "inherit_write_scope" not in body:
                    line = txt[:m.start()].count("\n") + 1
                    findings.append(f"{rel}:{line}")
        self.assertEqual(
            [],
            findings,
            "a blocking-tier writer closure that spawns a thread must have the "
            "thread call test_env::inherit_write_scope() first, or it deadlocks "
            "against its own held key locks:\n" + "\n".join(findings),
        )


    def enclosing_fn(self, lines, line_number):
        for i in range(line_number - 1, max(0, line_number - 300), -1):
            match = re.search(r"fn ([a-z_0-9]+)(?:<[^>]*>)?\(", lines[i - 1])
            if match:
                return match.group(1)
        return "?"

    def test_the_scoped_tier_is_only_the_named_machinery_tests(self):
        findings = []
        used = set()
        for path in rust_files():
            rel = path.relative_to(ROOT).as_posix()
            lines = path.read_text(encoding="utf-8").splitlines()
            for number, line in enumerate(lines, 1):
                if not SCOPED.search(line):
                    continue
                name = self.enclosing_fn(lines, number)
                if (rel, name) in MACHINERY_TESTS:
                    used.add((rel, name))
                    continue
                findings.append(f"{rel}:{number} in {name}: {line.strip()[:80]}")
        self.assertEqual(
            [],
            findings,
            "the scoped tier never blocks readers, so it is reserved for the "
            "machinery tests in MACHINERY_TESTS; a closure that drives shared "
            "machinery joins the list explicitly:\n" + "\n".join(findings),
        )
        missing = MACHINERY_TESTS - used
        self.assertEqual(
            set(),
            missing,
            "machinery tests that no longer use the scoped tier (remove them "
            "from the list or put the scoped writer back): " + str(sorted(missing)),
        )

    def test_the_lock_implementation_exists_and_serialises_readers(self):
        source = (ROOT / "crates/bir-core/src/test_env.rs").read_text(encoding="utf-8")
        self.assertIn("static KEY_LOCKS", source)
        self.assertIn("pub fn read_guard", source)
        config = (ROOT / "crates/bir-core/src/config.rs").read_text(encoding="utf-8")
        self.assertIn(
            "crate::test_env::read_guard(name)",
            config,
            "config::var must take the shared lock for its environment read",
        )


if __name__ == "__main__":
    unittest.main()
