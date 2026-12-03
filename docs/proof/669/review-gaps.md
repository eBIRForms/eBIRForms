# Review-of-#653 follow-up gaps

The #653 review deferred this sentence: “N4 and the host-owned generation, N5's wording, the mid-send reason text, the N7 wording, the submissions.json dry-run rank, N11–N13, the test gaps, F7, and the always-overwritten existing profile (already on main and in v0.2.0).” Each item is closed by a test:

| Deferred item | Closing test/evidence |
|---|---|
| N4 and host-owned filing generation | `an_amendments_first_save_is_one_transaction_and_keeps_the_filed_original`; `import_amendment_identity_uses_filing_generation` |
| N5's wording | `import_new_taxpayer_counts_the_profile`; `nsh/screens/settings/importState.test.ts` (“one restored item singular, zero parts left out”, “nothing restored, nothing skipped”) |
| Mid-send reason text | `nsh/screens/settings/importState.test.ts` (“truthful reasons are named separately”, including `skipped_mid_send`) |
| N7 wording | `nsh/screens/settings/importState.test.ts` (“restored with kept and skipped parts”, “truthful reasons are named separately”) |
| submissions.json dry-run rank | `import_submissions_dry_run_never_displaces_real_submission` |
| N11 duplicate rows | `import_merges_older_duplicate_rows_without_losing_a_sent_return`; `import_duplicate_merge_never_deletes_a_claimed_queued_copy` |
| N12 clock-skew/future timestamps | `import_far_future_timestamp_never_pins_a_row`; `import_far_future_existing_stamp_is_undated_for_all_kinds` |
| N13 unreadable backup parts | `import_reports_which_parts_cannot_be_read`; `import_reports_unreadable_receipts_manifest`; `import_reports_receipt_write_errors` |
| Test gaps | `import_writes_timestamps_in_canonical_utc_form`; `import_keyed_row_inserted_this_import_is_not_a_match_candidate`; `import_unparseable_timestamp_never_wins_across_rank`; `import_undated_filed_row_never_replaces_dated_draft` |
| F7 older-format year facts/forms list | `import_undated_year_facts_and_forms_skips_are_visible`; `import_reports_unreadable_yearly_forms_timestamps` |
| Always-overwritten existing profile | `without_creating_a_combined_archive_merges_what_is_here`; `a_round_trip_keeps_every_profile_field_but_the_id_and_credentials` |

The keyed-row regression, unreadable cross-rank protection and submissions dry-run rank were missing or wrong when this branch started and are new on this branch. The rest of the mappings identify the tests already carried by the base so the deferred list is enumerated rather than implied.
