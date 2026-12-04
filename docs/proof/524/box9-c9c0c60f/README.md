# #524 box 9 audit at `c9c0c60f`

macOS driven proof on scratch branch `rehearse/1070-on-1040b` at `c9c0c60f01e13149f0b22be404945af2f5f2aca5`, loopback mock accounts, scratch data only. `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1` and `BIR_SFTP_DRY_RUN=1` were set; the mock-account runner correctly refused the sign-in bypass. Recipes and watcher scripts are proof harness only.

## Results

| Case | Verdict | On-screen result / evidence |
|---|---|---|
| 1. Add them to this account completes and reports counts | **FAIL** | Directly clicking “Add them to this account” leaves the found-older-data page up with red text “Sign in to Buwiz before using eBIRForms.”; `owner-lock-page` never appears and no move starts. `unlocked-offer.png`, `unlocked-add-fails.png`, `unlocked-add-report.md`, `box9-add-proof.mp4`. Alternate path “Not now” → owner PIN reaches Home, but the offer does not return and no legacy taxpayer appears (`notnow-home-no-offer.png`). |
| 2. Same file offered/added twice | **Tests only; drive owed** | Cannot be driven until case 1 Add works. In-process test `legacy_claim::tests::a_crash_mid_add_is_finished_by_the_retry` covers the crash/retry side, while repeated-add behavior is not independently driven here. |
| 3. Killed mid-add finishes or offers Try again | **Tests only; drive owed** | Cannot be driven until case 1 Add works. `legacy_claim::tests::a_crash_mid_add_is_finished_by_the_retry` passed at `c9c0c60f`. |
| 4. Account B is not offered or shown A's older data | **PASS — no leak seen** | Account A opened the locked generated older data with old PIN `1357` and reached Home. After A signed out, account B signed in on the same device and saw empty first-run setup (“Who will use eBIRForms on this computer?”), with no migration offer, no legacy unlock page and no Home data. `case4-b-empty-first-run.png`; suite 5/5 pass in `case4-report.md`. |

Additional in-process tests at exact `c9c0c60f` (`core-tests.txt`):

- `legacy_claim::tests::a_crash_mid_add_is_finished_by_the_retry` — passed.
- `legacy_claim::tests::a_file_added_to_another_account_is_not_offered_to_this_one` — passed.
- `legacy_claim::tests::an_earlier_record_of_the_move_governs_a_reappearance` — passed.

## Exact unlocked-offer reproduction for the fixer

1. Exact tree `c9c0c60f01e13149f0b22be404945af2f5f2aca5`; macOS gpui-agent, mock loopback account A, scratch device, no auth bypass.
2. Fixture: test-only unlocked `legacy-fixture` at device-root `bir_data.db` (no `--locked`); roots `111111114` and `123456788`.
3. First launch: sign in as `account-a@example.com`, set owner PIN `1357`, choose solo, create valid taxpayer `00012345300000`.
4. Watcher copies the unlocked fixture beside the room only after that room has one taxpayer; then the app is relaunched in the same scratch device.
5. At relaunch the account is signed in and the room is owner-locked (the PIN was set in step 3), but `migration-offer` appears before `owner-lock-page`.
6. Offer text: “Tax profiles from an older version of eBIRForms were found on this device.” plus “Choose No only if this isn't yours…” and buttons “Add them to this account”, “No”, “Not now”.
7. Click “Add them to this account”: the same offer stays up and red text appears: “Sign in to Buwiz before using eBIRForms.”
8. `owner-lock-page` never appears within 20 s; receipt: `first-add` delivered, then `wait_until timed out: node owner-lock-page not found`.
9. Alternate path: click “Not now”, owner-unlock with PIN `1357`; Home opens with only the account taxpayer, the offer does not return, and no legacy taxpayer appears.
10. `app.log` has no refusal/trace line at all; nearest harness lines are `relaunch … same scratch device and data` then `fail at first-owner-lock: wait_until timed out: node owner-lock-page not found`.

## Files

- `box9-add-proof.mp4` — annotated recording of the failed direct Add path.
- `unlocked-offer.png` / `unlocked-add-fails.png` — the offer before and after Add.
- `notnow-home-no-offer.png` — Home after Not now + owner unlock, with no returning offer and no legacy data.
- `case4-a-legacy-unlock.png` / `case4-a-claimed-home.png` — account A's successful old-PIN claim.
- `case4-b-empty-first-run.png` — account B's empty first-run setup.
- `case4-report.md`, `unlocked-add-report.md`, `notnow-report.md` — gpui-agent run reports.
- `core-tests.txt` — focused in-process test results.
- `recipes/` — local proof-only recipes and watcher scripts.
