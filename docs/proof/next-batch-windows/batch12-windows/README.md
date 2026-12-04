# batch12-pre2 Windows proof

Exact source commit `b64af2d3d639b502124671b6d1462bc6ceaf17ae` (`origin/rehearse/batch12-pre2`), tree `bcacf26183c85c052eb872d767eb69d19efe96e5`, clean checkout. Pre-build tree check printed the required tree exactly. Build/test target: `C:\batch12-target`. Pinned NSH CLI: `nsh 0.6.1 (88cc9f2)`.

Environment: Windows Server 2022 build 20348; Rust `1.99.0`; Python `3.15.2`; `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`; cargo-only tests also had `BIR_AUTH_BYPASS=1`. Driven runs used loopback mock accounts without the auth bypass. `BIR_SFTP_LIVE` was never set. `nsh-check` and the screen-test pass were not run here after the conductor reassigned them to a third Windows machine.

## Results

| row | result |
|---|---|
| `cargo test --locked --workspace --no-fail-fast` | PASS — 5212 passed / 0 failed / 29 ignored |
| `cargo test -p bir-core --lib` | PASS — 2374 passed / 0 failed / 13 ignored |
| `cargo test -p bir-app-api --lib` | PASS — 1337 passed / 0 failed / 7 ignored |
| `legacy_claim`, three runs | PASS — 102 passed / 0 failed / 1 ignored in each run |
| `python -m unittest discover -s scripts/tests` | PASS — 1150 run, 0 failed, 135 skipped |
| `cargo fmt --all -- --check` | PASS |
| `cargo clippy --locked --workspace -- -D warnings` | PASS, rc 0 |
| driven `legacy-unlock-one-pin` | PASS 3/3 suites; 3/3 rows in every run |
| driven `legacy-v020-lock` | PASS 3/3 suites; 3/3 rows in every run |
| driven `legacy-v020-computer` | PASS 3/3 suites; 2/2 rows in every run |
| driven `sign-out-mock` | PASS 3/3 suites; 2/2 rows in every run |
| driven `second-account` | PASS 3/3 suites; 10/10 rows in every run |
| Windows-made real-v0.2.0 “Just me” upgrade | PASS — upgrade reached Home; relaunch owner PIN first/no Sign in; literal `2468` reached owner Home; `Solo Owner Test` / `222222225`; phone save showed `Changes saved` |
| app-log grep `the step-6 checkpoint was busy` | NO |

No driven or test failure occurred, so no main-`22606dda` comparison was triggered. The known Windows timing flake was not seen as a failure. Several print/profile tests printed the routine `running for over 60 seconds` progress lines but finished green.

## Driven rows

See `driven-summary.tsv`. Every suite used fresh state per round. `legacy-v020-computer` used `EBIR_TEST_OS_LOGIN=1`; its recipe never enters a machine password.

The Windows-made input file is preserved in `driven/windows-solo-round1/input-ui-made-w3.db`, SHA-256 `c8bfedf276a664a4dd56b8a35f5f8106a54ff60a8ecee121e75da88df1a7d3f4`. Literal digits `2468` were typed everywhere; no runner PIN variable was used. The reused fixed-tree suite contains an optional second-relaunch tail; the required first-relaunch/save proof completed green before that tail was stopped.

Key screenshots:

- owner PIN first/no Sign in: `driven/windows-solo-round1/owner-first-shots/003-no-signin-before-owner.png`
- owner Home: `driven/windows-solo-round1/owner-first-shots/005-home-frame.png`
- save proof: `driven/windows-solo-round1/runner/03-stage2-first-relaunch-save-window/relaunch-part-2-shots/011-settle-after-save.png`

## Logs

- `batch12-cargo.log` — workspace, `bir-core`, `bir-app-api`, and three `legacy_claim` runs.
- `batch12-python.log` — Python unittest discovery.
- `batch12-fmt.log` — fmt check.
- `batch12-clippy.log` — clippy with warnings denied.
- `driven/` — runner reports, receipts, screenshots, app/mock logs, input database copy/hash, and harness scripts.
