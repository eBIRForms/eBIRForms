# #527 closeout ledger

Tree: local integration of `origin/main` (`7b426ced`, the squashed join) with the heads of the account pieces available when this ledger was written: #842 `f8e2b3ad`, #846 `4dd32527`, #849 `3651ff38`, and #853 `3fdb4bca`. The closeout branch is local-only until the pieces merge; its code commits depend on those four pieces. #856 overlaps the same box-4 and box-21/22 work; #854, #839 and #840 are lock/import proof pieces for other issues and add no separate #527 box proof needed by this ledger.

Rule: MET means a test or driver proof exercises the real verb and the account boundary. Line numbers are of this integration tree and drift as code moves.

| box | state | proof / gap |
|---|---|---|
| 1 — a send is refused across an account change | MET | `f7_a_send_spawned_in_a_after_the_switch_takes_no_token`, `crates/bir-app-api/src/session.rs:4951`. |
| 2 — send notices are withdrawn at sign-out/room close | MET | `closing_the_account_withdraws_system_notifications`, `crates/bir-app-api/src/session.rs:2572`; close-reason variants at `:2609`, `:2616`, `:2623`; account switch control at `:2628`. |
| 3 — import is refused while a send is in flight | MET | `r1_a_send_registering_before_the_import_swap_is_seen`, `crates/bir-app-api/src/bir_module.rs:10258`. |
| 4 — foreign backup brings no send permissions or TIN list | MET | `a_foreign_database_backup_loses_send_grants`, `crates/bir-core/src/import.rs:3264`. The account-TIN list is memory-only in `bir-submit` and is never serialized into a database backup; the database permission half is proven by restore. |
| 5 — form sign-out saves last edits first | MET | `menu Sign Out saves a focused amount before the sign-out handler`, `nsh/screens/form/FormPageSignOutLeave.test.tsx:46`; Settings variant in the same file. |
| 6 — app-ended sessions reach open screens; saves never cross rooms | MET | `oauth_grant_is_not_written_after_the_room_changed`, `crates/bir-app-api/src/tax_profile_module.rs:4814`; `d1_sign_out_changes_the_stored_sign_in_and_the_gate_in_one_step`, `crates/bir-app-api/src/session.rs:7046`. |
| 7 — notices never cross accounts or expose taxpayer data | PARTLY | In-process rule is proven: `a_notice_with_no_known_owner_posts_nothing`, `crates/bir-core/src/background_cron.rs:4146`; `a_background_mail_check_with_no_known_owner_posts_no_notice`, `:4270`; fixed identifiers in `banner_texts_are_fixed_and_carry_no_identity`, `crates/bir-core/src/notification.rs:386`. Platform withdrawal is limited: Windows has no close verb (`docs/platforms/windows.md:188`) and Linux cannot close banners of an already-exited process (`docs/platforms/linux.md:210`). Owner decision needed, below. |
| 8 — job log is per account | MET | `the_job_log_is_kept_per_account_room`, `crates/bir-core/src/background_cron.rs:5747`. |
| 9 — assistant queued actions die across the switch | MET | `a_queued_command_dies_with_its_accounts_session`, `crates/bir-app-api/src/agent/session.rs:2348`. |
| 10 — screens refresh around lock/unlock | MET | `lockOwnerNow runs the session hooks: print previews close and the recovery key is gone`, `nsh/shell/lockSessionHooks.test.ts:10`. |
| 11 — calendar connection is per account | MET | `user_ids_that_differ_only_in_punctuation_never_share_an_entry`, `crates/bir-core/src/google_calendar.rs:1481`; `a_connect_save_is_refused_when_the_account_changes_mid_wait`, `:1507`; `a_sync_tick_drops_when_the_session_changes_mid_run`, `:1537`. |
| 12 — print previews close and never re-render across accounts | MET | `desktop: switching to another taxpayer closes the preview window, so nothing of the last taxpayer stays up`, `nsh/screens/print/print.test.tsx:116`; lock/session hook proof `nsh/shell/lockSessionHooks.test.ts:10`. |
| 13 — headless server and pre-move backup ownership | MET | `headless_opens_legacy_only_for_the_account_that_claimed_it`, `crates/bir-app-api/src/agent/headless.rs:1730`; `a_pre_rooms_backup_restores_only_for_the_account_it_belongs_to`, `crates/bir-app-api/src/bir_module.rs:10139`. |
| 14 — forgetting a key never turns sent into unsent | MET | `forgetting_the_device_key_while_a_send_is_in_flight_keeps_the_sent_outcome`, `crates/bir-core/src/background_cron.rs:4571`; the proof now switches to account B after the key is forgotten and rereads filing truth. |
| 15 — key check/removal are one step | MET | `the_forget_and_a_registration_never_interleave`, `crates/bir-app-api/src/session.rs:6833`. |
| 16 — background server reacts to server-ended sessions | MET | `serve_exits_on_the_account_change_through_the_relay_route`, `crates/bir-app-api/src/agent/headless.rs:2151`. |
| 17 — shutdown waits/refuses in-flight work correctly | MET | `requests_waiting_during_the_close_are_refused_not_left_hanging`, `crates/bir-app-api/src/agent/headless.rs:2923`. |
| 18 — account-change test covers the multi-account matrix | MET | `the_multi_account_matrix_two_and_three_accounts`, `crates/bir-app-api/src/agent/headless.rs:1827`. |
| 19 — no test-only feature reaches release | MET | Release-marker guard `scripts/android_bundle.py:208`; release keychain behavior `nsh/src/door.rs:1974`. |
| 20 — server-left queue state and manual clear | MET | `a_send_for_a_server_left_is_waiting_and_manually_resolvable`, `crates/bir-app-api/src/send_state.rs:756`; `a_send_waiting_for_a_server_left_can_be_cleared_by_hand`, `crates/bir-app-api/src/bir_module.rs:5811`. |
| 21 — same-account re-sign-in does not suppress notices | MET | `a_notice_of_the_same_account_posts_after_a_re_sign_in`, `crates/bir-core/src/background_cron.rs:4167`; same-account continuation control `crates/bir-app-api/src/session.rs:2628`. |
| 22 — mail-check notices follow the same account rule | MET | `a_background_mail_check_with_no_known_owner_posts_no_notice`, `crates/bir-core/src/background_cron.rs:4270`; same-account continuation `a_notice_of_the_same_account_posts_after_a_re_sign_in`, `:4167`. |
| 23 — in-flight Google callback is refused after close | MET | `a_cancel_during_the_callback_read_refuses_the_code`, `crates/bir-core/src/email/oauth_server.rs:718`. |
| 24 — close-during-import and late mail bind are refused | MET | `a_close_during_a_database_import_installs_nothing`, `crates/bir-app-api/src/bir_module.rs:10304` (red first: the import installed after its room closed); `a_late_oauth_bind_after_the_room_closed_is_refused`, `crates/bir-app-api/src/tax_profile_module.rs:4918`. |
| 25 — non-send jobs use the account's locked data | MET | `a_job_registered_under_one_account_never_fires_after_the_switch`, `crates/bir-core/src/background_cron.rs:3862`; email/calendar room proof `email_poll_and_calendar_use_the_tick_room`, `:5777`. |
| 26 — unfinished move with no account is uniform and neutral | MET | `migration_record_read_details_never_carry_os_paths`, `crates/bir-app-api/src/session.rs:3844`. |
| 27 — one account's in-progress move never finishes for another | MET | `a_stale_record_never_finishes_on_the_accounts_own_room`, `crates/bir-core/src/legacy_claim/tests.rs:1868`. |
| 28 — no other account sees the moving page/words | MET | `a_second_account_never_reads_moving_while_the_firsts_move_finishes`, `crates/bir-app-api/src/session.rs:4227`. |
| 29 — damaged room record does not stick on another-account | MET | `n3_a_store_row_naming_another_room_for_the_owner_is_refused`, `crates/bir-app-api/src/session.rs:3422`. |
| 30 — every device-store error class is classified | MET | `every_device_store_error_class_is_try_again_or_needs_support`, `crates/bir-app-api/src/session.rs:3482`; `repeated_ioerr_and_cantopen_open_failures_become_needs_support`, `:3566`. |
| 31 — moved old data never moves again despite unreadable record | MET | `a_reused_inode_never_finishes_on_the_accounts_own_room`, `crates/bir-core/src/legacy_claim/tests.rs:2158`. |
| 32 — repeated add/reused file id stays correct | MET | `two_claims_in_one_process_never_overlap`, `crates/bir-core/src/legacy_claim/tests.rs:2018`. |
| 33 — final-step import failure rolls back | MET | `final_cut2_restore_placeholder_failure_rolls_back_copy_record`, `crates/bir-app-api/src/bir_module.rs:8994`. |
| 34 — sign-out/sign-in leaves first move untouched and resumable | MET | `n1_sign_out_during_the_claim_opens_nothing`, `crates/bir-app-api/src/session.rs:4526`; `a_cut_at_every_step_resumes_to_the_same_end`, `crates/bir-core/src/legacy_claim/tests.rs:1492`. |
| 35 — notification withdrawal is platform-honest | PARTLY | Withdrawal is invoked on every owner-ending close (box 2 proofs). Platform documents state the current OS limits: macOS signed release withdraws (`docs/platforms/macos.md:103`); Windows cannot withdraw daemon-delivered notices (`docs/platforms/windows.md:188`); Linux cannot close handles held by an exited process (`docs/platforms/linux.md:210`); iOS/Android withdrawal behavior is written at `docs/platforms/ios.md:27` and `docs/platforms/android.md:51`. Owner decision needed whether these platform docs satisfy “release notes name the platforms”. |
| 36 — ownership compares server plus account | MET | `the_account_check_compares_the_owner_not_the_raw_url`, `crates/bir-app-api/src/agent/headless.rs:2630`; normalized-origin send tests `crates/bir-app-api/src/send_state.rs:756`. |
| 37 — review timing windows/test gaps are enumerated and closed | MET | `a_cut_at_every_step_then_a_second_account_signs_in`, `crates/bir-core/src/legacy_claim/tests.rs:1539`; `the_multi_account_matrix_two_and_three_accounts`, `crates/bir-app-api/src/agent/headless.rs:1827`; #853 enumerates the named windows in its proof. |
| 38 — failed retry of another move is definitive and neutral | MET | `a_foreign_transient_in_the_link_window_is_definitive_and_neutral`, `crates/bir-core/src/legacy_claim/tests.rs:2184`. |
| 39 — refused rooms leave no folder; ids are checked | MET | `l1_a_mismatched_room_never_opens_for_the_owner`, `crates/bir-app-api/src/session.rs:4338`. |
| 40 — test-only failure switches reset per test | MET | `the_test_guard_is_the_production_room_open_rule`, `crates/bir-core/src/legacy_claim/tests.rs:2453`; session invariant reset coverage `crates/bir-app-api/src/session.rs:4383`. |
| 41 — every move cut is followed by a second account sign-in | MET | `a_cut_at_every_step_then_a_second_account_signs_in`, `crates/bir-core/src/legacy_claim/tests.rs:1539`; `a_cut_after_the_empty_aside_then_a_second_account_signs_in`, `:1752`. |
| 42 — room-owner invariant runs in invariant checks too | MET | Invariant-break proofs at `crates/bir-app-api/src/session.rs:4383`, `:4398`, `:4417`; `check_invariants` includes the owner rule at `:2185`. |

## Counts

MET 40 / PARTLY 2 / NOT MET 0.

## Owner decision needed

Boxes 7 and 35 are blocked on the same platform decision. Exact question for the owner:

> Windows' notification backend exposes no verb that closes an already-delivered banner, and Linux can close only handles still held by the showing process, so a banner left by an exited Linux process cannot be withdrawn. The platform documents now state these limits. Is that written platform-limit disclosure sufficient for boxes 7 and 35, or must the release block until Windows and exited-process Linux banners are removed by a platform-specific mechanism?

If the answer is “written disclosure is sufficient”, boxes 7 and 35 become MET and “Closes #527” is honest. If not, the remaining work is platform-specific notification withdrawal, not more account logic.
