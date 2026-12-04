# 1070 lock-matrix runtime evidence — 2c88f160

Exact tested head: `2c88f1608aaad3fb053737608d747ad6409afc2c`  
Exact tree: `c831655d66b4bf40d4b83fc8d620ceed2c51a66f`  
Worktree: `$HOME/repos/ebirforms-lockmain`  
Evidence root: `$HOME/proofs/lock-sweep-ios/1070-2c88`

Safety: gpui-agent visible iPhone/iPad Simulators; loopback mock account server `127.0.0.1:3008`; `BIR_AUTH_BYPASS` unset by the wrapper; `EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BUWIZ_NO_KEYCHAIN=1`; no production relay/BIR and no send. Nothing was committed, pushed, posted, or publicly commented.

Lifecycle substitute used in every valid row: visible Simulator Home keyboard shortcut, visible app-switcher keyboard shortcut, then a CoreGraphics mouse tap on the NshDev app-switcher card. This is user-like visible UI but a substitute for a finger swipe-up/app-card tap. Every lock cycle waited 30 real seconds in background (`background-wait-seconds=30` in each lifecycle log).

## Result table

| row | iPhone | iPad | result / evidence |
|---|---|---|---|
| 1. Help-desk recovery-key step, 30 s locked | PASS, head `2c88f160` | PASS, head `2c88f160` | `setup-key-card`, `setup-key-done`, and `lock-client-sign-in` absent while locked; correct owner PIN returned the same recovery-key page; last-four comparison matched (iPhone `G9TW`/`G9TW`, iPad `MEKA`/`MEKA`); `I wrote it down` then reached Home. No full key in pushable evidence. |
| 2. Older-data offer, 30 s locked | PASS for both answers, head `2c88f160` | PASS for both answers, head `2c88f160` | PIN page alone while locked; offer absent semantically; client link absent; correct owner PIN returned the offer. `Not now` and `Add` both reached Home. Evidence proves page return/dismissal/Home; it does not independently audit imported legacy rows. |
| 3. Finished help-desk approximation, client PIN, client background | PASS, head `2c88f160` | PASS, head `2c88f160` | `Client sign-in` offered on owner lock; client page only; correct client PIN scoped to client; after 30 s background the owner PIN page returned; owner PIN reached owner Home/scope. |
| 4. Owner Home → 30 s background → client sign-in → Back to owner PIN → owner PIN | PASS, head `2c88f160` | PASS, head `2c88f160` | Correct owner PIN reached Home at once; `sign-in` absent after owner proof. This is the isolated row and it did not fail on the final head. |
| 5. Client sign-in page itself backgrounded 30 s | PASS, head `2c88f160` | PASS, head `2c88f160` | After return only the owner lock/PIN page was present; `sign-in` and `auth-tin` absent beneath it; owner PIN reached Home; `sign-in` remained absent. |
| 6. Face ID client-session end | UNTESTED / harness-blocked | not attempted | Two focused iPhone harness attempts could not validly complete the real simulator Face ID proof. Details below. |
| Secondary VoiceOver/Switch Control check on main `ec0c208b` | not run | not run | Not reached; fixed-head matrix work consumed the run. |

## Important harness approximations

Rows 3–6 did not perform a literal complete help-desk setup UI flow. They seeded owner/client profiles through the debug data plane and set `client_handoff=1` directly in the scratch room SQLite database through a runner-only harness step. `access_mode` was not set to `helpdesk`. They are evidence for the final-head lock/client-entry behavior only under that approximation, not evidence about the settings UI or the real help-desk setup wizard.

Row 2 used a runner-only `offer-fixture`: generated legacy scratch data, a stable mock user (`user-offer-a`) and room store, and a valid Argon2id owner-PIN hash for the invented PIN `1357` seeded directly into the scratch device store. This was necessary because the runner's data plane cannot probe while the owner gate is locked. Early row2 attempts ending at `Sign in to Buwiz before using eBIRForms` are invalid harness attempts, not product results.

## Row 6 detail

- Attempts before the environment repair never reached `biometric-offer-page` because `EBIR_TEST_OS_LOGIN` did not reach the iOS child process.
- After a temporary harness-only `justfile` propagation repair, `biometric-offer-page` appeared and the offer recipe passed.
- A notifyutil Matching Face loop left the app covered/inactive and the next recipe failed with `occluded_by: app-switcher-cover`.
- A second focused attempt used macOS accessibility presses of Simulator `Features > Face ID > Enrolled` / `Matching Face`. The run reached the actual client lock cycle, but biometric enrollment/proof was not established: clicking `lock-biometric` failed as `target_gone: lock-biometric`. Therefore row 6 is not a product pass or product failure; it is harness-blocked at the simulator Face ID answer/enrollment path.
- The owner-lock screenshot in that invalid row6 attempt still showed the `Client sign-in` link after client-session backgrounding. That alone is not reported as a failure because the row6 expectation did not say the link must be absent, and the row did not reach its required Face ID proof.

## Key evidence paths

Row 1:
- iPhone lock after return: `row1-iphone/02-lock1070-row1-recovery/008-lock-after-return.png`
- iPhone redacted same-key page after unlock: `row1-iphone/02-lock1070-row1-recovery/013-key-after-unlock.png`
- iPhone Home after `I wrote it down`: `row1-iphone/02-lock1070-row1-recovery/015-home-after-done.png`
- iPhone app-switcher cover: `row1-iphone/lifecycle/row1-iphone-01-20-switcher.png`
- iPad redacted same-key page after unlock: `row1-ipad/02-lock1070-row1-recovery/013-key-after-unlock.png`

Row 2:
- iPhone Not now: `row2-notnow-iphone4/02-lock1070-row2-notnow/005-lock-after-return.png`, `009-offer-after-unlock.png`, `011-home-after-answer.png`
- iPhone Add: `row2-add-iphone/02-lock1070-row2-add/005-lock-after-return.png`, `009-offer-after-unlock.png`, `011-home-after-answer.png`
- iPad Not now: `row2-notnow-ipad/02-lock1070-row2-notnow/005-lock-after-return.png`, `009-offer-after-unlock.png`, `011-home-after-answer.png`
- iPad Add: `row2-add-ipad/02-lock1070-row2-add/005-lock-after-return.png`, `009-offer-after-unlock.png`, `011-home-after-answer.png`

Row 3:
- iPhone client scope: `row3-iphone/07-lock1070-row3-after-client/003-client-scope.png`
- iPhone owner lock after client background: `row3-iphone/07-lock1070-row3-after-client/008-owner-lock-after-client-background.png`
- iPhone owner Home/scope: `row3-iphone/07-lock1070-row3-after-client/010-owner-home.png`
- iPad equivalents: `row3-ipad/07-lock1070-row3-after-client/003-client-scope.png`, `008-owner-lock-after-client-background.png`, `010-owner-home.png`

Row 4:
- iPhone owner-PIN page returned: `row4-iphone7/06-lock1070-row4-back-owner/002-owner-pin-page-returned.png`
- iPhone no Sign-in page after owner PIN: `row4-iphone7/07-lock1070-row4-owner-unlock/003-signin-absent-after-owner-pin.png`
- iPhone Home after owner PIN: `row4-iphone7/07-lock1070-row4-owner-unlock/004-home-after-owner-pin.png`
- iPad equivalents: `row4-ipad/06-lock1070-row4-back-owner/002-owner-pin-page-returned.png`, `row4-ipad/07-lock1070-row4-owner-unlock/003-signin-absent-after-owner-pin.png`, `row4-ipad/07-lock1070-row4-owner-unlock/004-home-after-owner-pin.png`

Row 5:
- iPhone PIN page alone after sign-in background: `row5-iphone/05-lock1070-row5-signin-cover/014-lock-after-signin-return.png`
- iPhone semantic absent evidence: `row5-iphone/05-lock1070-row5-signin-cover/015-signin-absent-under-lock.png`
- iPhone Home after owner PIN: `row5-iphone/05-lock1070-row5-signin-cover/018-home-after-owner-pin.png`
- iPad equivalents: `row5-ipad/05-lock1070-row5-signin-cover/014-lock-after-signin-return.png`, `015-signin-absent-under-lock.png`, `018-home-after-owner-pin.png`

Row 6 harness evidence:
- First post-repair attempt failure: `row6-iphone5/06-lock1070-row6-open-client/failure.png` (`app-switcher-cover` occlusion)
- Second focused attempt owner lock before missing biometric target: `row6-iphone-menu/08-lock1070-row6-faceid-return/005-owner-lock-after-client-background.png`
- Second focused attempt failure receipt: `row6-iphone-menu/08-lock1070-row6-faceid-return/receipt.json`

## Commands

All rows used the wrapper:

```bash
ROOT1070=$HOME/proofs/lock-sweep-ios/1070-2c88 \
  $HOME/proofs/lock-sweep-ios/run1070.sh <udid> <suite> <label> <trigger> <cardx> <cardy>
```

Representative exact invocations are preserved in the `*-driver.log` files beside each row. Row2 also used `MOCK_STATE=$HOME/proofs/lock-sweep-ios/1070-c32b/mock-state-offer`. The wrapper itself exports the safety pins, unsets `BIR_AUTH_BYPASS`, boots only the target simulator, starts the lifecycle actor, and invokes:

```bash
cd $HOME/repos/ebirforms-lockmain && \
  just e2e ios <suite> --accounts mock --out $HOME/proofs/lock-sweep-ios/1070-2c88/<label>
```

## Redaction check

A byte-pattern scan of `$HOME/proofs/lock-sweep-ios/1070-2c88` found zero complete recovery-key-shaped strings in text-like artifacts. The row1 pushable PNGs have the recovery-key characters covered by a black band; full-key originals are outside this evidence root under the private unredacted folder.

## Invalid/harness rows not counted

- `row2-notnow-iphone`, `row2-notnow-iphone2`, `row2-notnow-iphone3`: invalid harness iterations before the sign-in/owner-proof fixture was corrected.
- `row4-iphone` through `row4-iphone5`: invalid harness attempts around the client-handoff settings UI/data seeding. Valid row4 evidence is `row4-iphone7` (and `row4-iphone6` also passed).
- `row6-iphone` through `row6-iphone5`: invalid FaceID harness iterations; none count as row6 product evidence.

## Anything acting or appearing without the correct owner PIN

No such action was proven in valid rows 1–5 on the final head. In particular, the recovery-key completion node was absent while locked, the migration offer was absent while locked, and the client sign-in page was absent after the sign-in-page background lock. Row6 did not reach a valid biometric proof, so it contributes no product conclusion.
