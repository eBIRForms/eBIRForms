# #524 audit at batch-1040 `62e82f8b`

macOS driven proof on `origin/test/linux-windows/batch-1040` at `62e82f8b7ae3d7bfc183b808eee0bde498a0987b` (main `26455b3b` plus #1040), with loopback mock accounts and scratch data only. The runner correctly refuses `BIR_AUTH_BYPASS=1` in mock-account mode, so the documented mock exception applied; `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1` and `BIR_SFTP_DRY_RUN=1` were set.

Harness disclosure: the checked-in test-only fixture generator wrote the locked pre-rooms database. The local proof-only runner augmentation then added fixed invented authenticator and recovery-key credentials after generation so every visible choice could be photographed. App production code under test was exactly the audited tree. These harness edits were not pushed here.

## Nine-box judgment

| Box | Verdict | Proof / what happens instead |
|---|---|---|
| 1. Unlock choices and retry limit | MET | `legacy-unlock-one-pin` passed 2/2. `unlock-page.png` shows Old PIN, authenticator code, recovery key, Use this computer's login and Not mine; correct PIN `1357` reached Home in `pin-success-home.png`. `legacy_claim::tests::the_legacy_unlock_is_limited` passed: six wrong tries lock out even the right PIN and the wait survives relaunch. |
| 2. Not mine untouched, empty room | MET | `legacy524-notmine` passed. `notmine-before.png` is the offer page; `notmine-empty-room.png` lands on first-run “Set a PIN for this device”. `not_mine_gives_an_empty_room_and_leaves_the_file` and `not_mine_leaves_the_file_byte_for_byte` passed. |
| 3. Computer login fresh, no password box, Linux support | MET | The driven page offers “Use this computer's login” (`unlock-page.png`). `computer_login_is_accepted_once_per_claim`, `computer_login_is_usable_again_when_the_claim_ends`, `computer_login_without_os_proof_is_wrong_and_counted`, `computer_login_offered_again_when_the_unlock_died_before_the_record`, and `a_cut_at_unlocked_offers_the_computer_login_again` passed. macOS uses the system `deviceOwnerAuthentication` sheet; Windows uses Hello; other targets return unavailable, and the page tells Linux users how to reach support instead of showing a password box. |
| 4. No account/TIN in prompt; never main thread | MET | The legacy reason is the fixed string “Confirm it is you to open the older data.” (`nsh/screens/auth/migration.tsx`), with no account or TIN. `room_session::tests::legacy_computer_login_prompt_leaves_the_verbs_own_thread` passed: the verb returns before proof and the prompt runs on `legacy-os-proof`, not the caller/engine thread. |
| 5. Carried-over review items closed | MET | Procedural box: #833 and #877 are merged; #877 is the close-out proof/ledger named by the earlier audit. |
| 6. Interim cross-account sharing gone | MET | `second_account_mid_claim_moves_nothing_into_the_first_room`, `a_practice_account_never_claims`, `a_file_added_to_another_account_is_not_offered_to_this_one`, `an_earlier_record_of_the_move_governs_a_reappearance`, and `a_reused_inode_never_finishes_on_the_accounts_own_room` passed. The claim is bound to its claimant and room rather than every signed-in account. |
| 7. Test-only pre-rooms fixture plus real v0.2.0 coverage | NOT MET here; covered by open PR #909 | The test-only generator exists and the generated pre-rooms fixture was driven successfully, but the tree's released-v0.2.0 proof is incomplete: `docs/proof/524/README.md` and `legacy_claim/rehearsal.rs` refer to `docs/proof/524/v0.2.0-release-produced.db`, while that file is absent from `62e82f8b`. The migrations test `test_legacy_db_runs_incremental_migrations` uses a synthetic unversioned database, not a real file written by public v0.2.0. Open draft PR #909 explicitly carries the released-v0.2.0 database fixture, generator, per-table move proof and driven unlock evidence. |
| 8. Move reports restored/kept/skipped; aside rule | MET | `pin-success-home.png` shows the visible toast “Restored 4 items.” after correct-PIN migration. `moveCountsSentence` is covered in `nsh/screens/auth/migration.test.tsx` (`Restored 2 items. Kept 1 item already in this account. Skipped 3 items.`). `offer_add_leaves_the_file_in_place_when_anything_is_kept` passed and proves the old file is left in place when anything is kept. |
| 9. “Add them to this account” works, including twice/interruptions/other claims | NOT MET; no listed open PR covers this exact visible failure | Driven `legacy524-offer-suite` reached the found-older-data page (`offer-first.png`), but clicking “Add them to this account” left the page up with “Sign in to Buwiz before using eBIRForms.” (`offer-add-fails-signin.png`, recording `offer-add-failure.mp4`); `owner-lock-page` never appeared and the move did not start. Core interruption/reappearance tests passed (`a_crash_mid_add_is_finished_by_the_retry`, `a_file_added_to_another_account_is_not_offered_to_this_one`, `an_earlier_record_of_the_move_governs_a_reappearance`), but the visible Add action itself failed before them. #1070 covers interrupted moves and a locked-offer overlap; #1072 covers where moved originals are kept; #1079 covers move-lock/proof gaps; none names this sign-in/lock-gate failure. |

Settings-only-room note: that shape was not encountered in this audit; per the conductor's narrowing, no root-cause work was done here.

## Files

- `unlock-page.png` — locked older-data page with all credential choices.
- `pin-success-home.png` — Home after the correct old PIN, with “Restored 4 items.”
- `pin-report.md` — correct-PIN run report.
- `notmine-before.png` / `notmine-empty-room.png` — Not mine before/after.
- `notmine-report.md` — Not-mine run report.
- `offer-first.png` — found-older-data offer.
- `offer-add-fails-signin.png` — failure after clicking Add.
- `offer-add-failure.mp4` — recording of the driven Add failure.
- `offer-report.md` — offer run report.
