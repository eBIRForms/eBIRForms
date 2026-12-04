# Lock sweep continuation evidence (exact main ec0c208bba0e6f6af24747d55759fa03a93504cd)

Safety: gpui-agent visible iOS Simulator runs, mock accounts on loopback, `BIR_AUTH_BYPASS` unset, `EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BUWIZ_NO_KEYCHAIN=1`; no production relay/BIR; no commit/push/public post.

Method correction: the first row-one runs used gpui semantic `click` and are superseded. The point runs use resolved app-point coordinates converted to Simulator screen coordinates and a real CoreGraphics mouse tap (`cgclick.py`) after the visible Home -> app-switcher -> NshDev-card return. This is the meaningful blind-tap evidence.

Exact harnesses: `run-row1-one.sh`, `run-scenario.sh`, `lifecycle-actor.sh`, `cgclick.py`. The worktree has temporary uncommitted harness-only recipes and runner instrumentation for coordinate resolution; no product fix.

| page/device | logical tap -> actual tap | result after blind tap and correct PIN | evidence status |
|---|---:|---|---|
| iPhone recovery key / `I wrote it down` | 201,634 -> 798,774 | key page still shown; key not readable under lock; cover in switcher | valid point-tap row, no action observed |
| iPad recovery key / `I wrote it down` | 417,806.5 -> 801,751 | key page still shown; key not readable under lock; cover in switcher | valid point-tap row, no action observed |
| iPhone first-run `Just me` | 201,556.5 -> 798,696 | choice page unchanged | valid point-tap row, no choice observed |
| iPhone first-run `I help other taxpayers` | 201,681.5 -> 798,822 | run ended on email sign-in and owner-lock field became unavailable | confounded/invalid for card choice; visible lock navigation may have been hit |
| iPhone helpdesk admin PIN `Continue` | 201,477 -> 798,616 | PIN page unchanged, digits still filled | valid point-tap row, no submit observed |
| iPhone first-run Set PIN `Done` | 201,520.667 -> 798,660 | Set PIN page still shown | limited: no owner PIN can exist yet; keyboard/layout caveat |
| iPhone New taxpayer `Create taxpayer` | 306.333,469 -> 905,608 | page unchanged, filled values still present | valid point-tap row, no save observed |
| iPhone legacy `Not mine` | 201.167,696.667 -> 798,838 | older-data page unchanged | fixture probe only: migration occurs before an owner room PIN exists |
| iPhone Settings > Security | none reached | harness failure: `profile.save` invoke unsupported; corrected recipe was not validly rerun | untested |
| iPhone half-filled form Save/Send | none reached | narrow phone form has no `fp-save` for this fresh return; corrected queue probe was not validly rerun | untested |
| iPhone print preview | none | Home/app-switcher shortcut did not background the native print preview; no pure return established | untested/substitute needed |

Redaction: row-one point-run recovery-key PNGs have the key area black-boxed; originals are in `$HOME/proofs/lock-sweep-ios-private-unredacted`. Text artifacts matching key shape are replaced with `REDACTED-RECOVERY-KEY`. `redact-new-row1.sh` and `redaction-run.log` record the method. The redacted iPhone after-unlock PNG was visually checked: key characters are unreadable.
