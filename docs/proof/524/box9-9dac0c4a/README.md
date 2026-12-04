# #524 box 9 first fixed-head drive at `9dac0c4a`

macOS driven proof on scratch branch `rehearse/524-box9-add` at `9dac0c4a062f2df562da30d8cba3acbc0343a4eb`, loopback mock account A, scratch data only. `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1` and `BIR_SFTP_DRY_RUN=1` were set; mock mode correctly ran without the sign-in bypass. The local suite files and watchers here are proof harness only.

## Blocking result

The new owner-lock ordering is present, but the visible offer does not return after the owner unlock:

1. An unlocked generated older file is planted beside the account room after account A creates `00012345300000`; the watcher copy completed before the relaunched process started.
2. Relaunch shows `owner-lock-page` first; `migration-offer` is absent while locked (`owner-lock-first.png`).
3. Owner PIN `1357` opens Home directly. Twenty seconds later `migration-offer` is still absent and Home shows only `EXISTING ACCOUNT TAXPAYER` / `000-123-453` (`home-no-offer-after-unlock.png`).
4. Add is unreachable, so cases 1–3 cannot be driven on this head.

The host-side gate test `room_session::tests::an_unlocked_offer_waits_for_the_owner_unlock_then_adds` passed at the same head (`host-gate-test.log`), so the failure is the NSH shell's refresh path rather than the host rule itself. On boot `readAccountOpen()` reads migration state while the owner room is still locked and receives `none`; the poll stops. After `verify_owner_pin` succeeds, `ownerPinAccepted()`/`accountOpened()` opens Home without calling `rereadMigration()` again.

Files: `owner-lock-offer-missing.mp4`; `case1-report.md`, `case1-recorded-report.md`, `case1-receipt.json`, the screenshots above, focused in-process results in `core-tests.log`, and the proof-only recipes/watchers under `recipes/`. In-process tests passed: `a_crash_mid_add_is_finished_by_the_retry`, `a_file_added_to_another_account_is_not_offered_to_this_one`, `an_earlier_record_of_the_move_governs_a_reappearance`, and `a_cut_at_every_step_resumes_to_the_same_end`.
