# PR 1100 proof: lock while a money amount is still debouncing

Scenario: sign in with a mock account, create/open 2551Q, click Amended Return = Yes so the draft exists, type `1234.56` into item 15 without clicking away, lock while the value is still inside the form debounce, unlock, reopen the saved draft from Filings, then inspect item 15.

The before tree is main app code at `5ed1361b` exactly: the only extra commits are the approved iOS lock-relaunch harness commits `a249eec5` and `6645df2e`, which touch only `agent-recipes/` and `scripts/`; `git diff 5ed1361b 6645df2e -- nsh crates` is empty. The after tree is that same harness plus PR #1100 `9f6d6c53c` cherry-picked locally as proof commit `b4cb3ba0`; nothing was pushed to PR #1100.

| platform | before | after |
|---|---|---|
| macOS, in-app owner lock | item 15 value was `""`, expected `1,234.56` | item 15 value was `1,234.56` |
| iPhone 17 Pro Max simulator, background + kill + agent-path relaunch | item 15 value was `""`, expected `1,234.56` | item 15 value was `1,234.56` |

## Media

- `after-lock-relaunch.gif` — 9.7 s after-side iPhone flow, under 8 MB.
- `before-ios-lock.mp4`, `after-ios-lock.mp4` — full iPhone lock/background/kill/relaunch recordings.
- `before-ios-reopen.mp4`, `after-ios-reopen.mp4` — iPhone draft reopen recordings.
- `before-macos-amount.png`, `after-macos-amount.png`, `before-ios-amount.png`, `after-ios-amount.png` — screenshots at the final item-15 assertion.
- `after-ios-typed-before-lock.png` and `after-ios-lock-pin.png` — typed amount before lock and the owner PIN page after relaunch.

## Receipts

`before-mac/`, `after-mac/`, `before-ios/`, and `after-ios/` hold the runner reports, run logs, and the final assertion receipts. `recipes/` holds the local proof recipes used for the comparison.

Safety: mock account server only, scratch databases, `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, and `BIR_SFTP_DRY_RUN=1`; no production relay, account server, BIR service, real taxpayer data, keychain, upload, or filing.
